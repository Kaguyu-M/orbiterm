//! Authentication: password, keys and certificates, agent, keyboard-interactive, second factor.

use super::*;

/// Who asks the user, and the deadline paused while they answer.
struct Asker<'a> {
    prompter: Option<AuthPrompter>,
    host: &'a str,
    user: &'a str,
    waiting: &'a Waiting,
}

pub(super) async fn authenticate(
    handle: &mut Handle<ClientHandler>,
    host: &str,
    user: &str,
    creds: Credentials,
    agent: bool,
    prompter: Option<AuthPrompter>,
) -> AppResult<()> {
    let waiting = Waiting::new();
    let ask = Asker { prompter, host, user, waiting: &waiting };
    idle_deadline(authenticate_inner(handle, user, creds, agent, &ask), &waiting, AUTH_TIMEOUT)
        .await
        .ok_or_else(|| AppError::Conn(tr!("le serveur SSH ne répond plus pendant l'authentification", "the SSH server stopped answering during authentication")))?
}

async fn authenticate_inner(
    handle: &mut Handle<ClientHandler>,
    user: &str,
    creds: Credentials,
    agent: bool,
    ask: &Asker<'_>,
) -> AppResult<()> {
    if agent {
        match crate::agent::authenticate(handle, user).await? {
            AuthResult::Success => return Ok(()),
            AuthResult::Failure { remaining_methods, partial_success: true } => {
                return second_factor(handle, user, &remaining_methods, None, ask).await;
            }
            AuthResult::Failure { .. } => {}
        }
    }
    match creds {
        Credentials::Agent => Err(AppError::NeedPassword),
        Credentials::Password(password) => {
            match handle.authenticate_password(user, password.clone()).await? {
                AuthResult::Success => return Ok(()),
                AuthResult::Failure { remaining_methods, partial_success: true } => {
                    return second_factor(handle, user, &remaining_methods, Some(&password), ask).await;
                }
                AuthResult::Failure { .. } => {}
            }
            // Many servers only enable keyboard-interactive: the password answers the
            // "Password:" prompt, other questions (one-time code…) go to the user.
            keyboard_interactive(handle, user, Some(&password), ask).await
        }
        Credentials::Key { path, passphrase, cert } => {
            // OpenSSH, PEM or PuTTY .ppk
            let key = match crate::keygen::load(&path, passphrase.as_deref()) {
                Ok(k) => k,
                Err(AppError::NeedPassphrase) => return Err(AppError::NeedPassphrase),
                Err(e) => {
                    if passphrase.is_none() && e.to_string().to_lowercase().contains("encrypt") {
                        return Err(AppError::NeedPassphrase);
                    }
                    return Err(AppError::Ssh(tr!("clé {} : {}", "key {}: {}", path.display(), e.to_string().trim_start_matches("Configuration : ").trim_start_matches("Configuration: "))));
                }
            };
            let cert = certificate_for(cert.as_deref(), &path, &key)?;
            key_auth(handle, user, key, cert, ask).await
        }
    }
}

/// The OpenSSH certificate to present with the key at `key_path`: `explicit`, else
/// `<key>-cert.pub` (as `ssh` does) when that file exists.
pub fn certificate_for(explicit: Option<&Path>, key_path: &Path, key: &PrivateKey) -> AppResult<Option<Certificate>> {
    let path = match explicit {
        Some(p) => p.to_path_buf(),
        None => {
            let auto = cert_path(key_path);
            if !auto.is_file() {
                return Ok(None);
            }
            auto
        }
    };
    let text = std::fs::read_to_string(&path)
        .map_err(|e| AppError::Config(tr!("certificat {} : {e}", "certificate {}: {e}", path.display())))?;
    let cert = Certificate::from_openssh(text.trim())
        .map_err(|e| AppError::Config(tr!("certificat {} : {e}", "certificate {}: {e}", path.display())))?;
    if cert.public_key() != key.public_key().key_data() {
        if explicit.is_none() {
            // a stale -cert.pub left next to a regenerated key: ignored, as ssh does
            log::warn!("certificat {} : ne correspond pas à la clé, ignoré", path.display());
            return Ok(None);
        }
        return Err(AppError::Config(tr!("le certificat {} ne correspond pas à la clé privée", "the certificate {} does not match the private key", path.display())));
    }
    Ok(Some(cert))
}

/// `id_ed25519` → `id_ed25519-cert.pub` (`cle.ppk` → `cle-cert.pub`).
pub fn cert_path(key_path: &Path) -> PathBuf {
    let base = match key_path.extension().and_then(|e| e.to_str()) {
        Some(e) if e.eq_ignore_ascii_case("ppk") || e.eq_ignore_ascii_case("pem") => key_path.with_extension(""),
        _ => key_path.to_path_buf(),
    };
    let mut name = base.file_name().unwrap_or_default().to_os_string();
    name.push("-cert.pub");
    base.with_file_name(name)
}

/// Why a certificate cannot be used now (expired, not yet valid), None when it can.
pub fn certificate_problem(cert: &Certificate) -> Option<String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let date = |t: u64| {
        chrono::DateTime::from_timestamp(t.min(i64::MAX as u64) as i64, 0)
            .map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string())
            .unwrap_or_default()
    };
    if now < cert.valid_after() {
        return Some(tr!("le certificat SSH n'est valable qu'à partir du {}", "the SSH certificate is only valid from {}", date(cert.valid_after())));
    }
    if now >= cert.valid_before() {
        return Some(tr!("le certificat SSH a expiré le {}", "the SSH certificate expired on {}", date(cert.valid_before())));
    }
    None
}

/// Signs with a key file: an ordinary key here, a FIDO2 security key by its authenticator (the
/// deadline paused while the user touches it).
struct KeySigner<'a> {
    key: Arc<PrivateKey>,
    sk: Option<Arc<crate::fido::SkKey>>,
    waiting: &'a Waiting,
    error: Option<String>,
}

impl russh::Signer for KeySigner<'_> {
    type Error = russh::AgentAuthError;

    async fn auth_sign(
        &mut self,
        _id: &russh::keys::agent::AgentIdentity,
        hash: Option<russh::keys::HashAlg>,
        mut to_sign: Vec<u8>,
    ) -> Result<Vec<u8>, Self::Error> {
        use russh::keys::ssh_encoding::Encode;
        let Some(key) = self.sk.clone() else {
            let blob = crate::agent::sign(&self.key, hash, &to_sign).map_err(|e| {
                self.error = Some(e.to_string());
                russh::keys::Error::AgentFailure
            })?;
            (blob.len() as u32).encode(&mut to_sign).map_err(russh::keys::Error::from)?;
            to_sign.extend_from_slice(&blob);
            return Ok(to_sign);
        };
        let data = to_sign.clone();
        self.waiting.asking.store(true, std::sync::atomic::Ordering::SeqCst);
        let r = tokio::task::spawn_blocking(move || crate::fido::sign(&key, &data)).await;
        *self.waiting.since.lock().unwrap_or_else(|e| e.into_inner()) = std::time::Instant::now();
        self.waiting.asking.store(false, std::sync::atomic::Ordering::SeqCst);
        let blob = match r {
            Ok(Ok(b)) => b,
            Ok(Err(e)) => {
                self.error = Some(e.to_string());
                return Err(russh::keys::Error::AgentFailure.into());
            }
            Err(_) => return Err(russh::keys::Error::AgentFailure.into()),
        };
        (blob.len() as u32).encode(&mut to_sign).map_err(russh::keys::Error::from)?;
        to_sign.extend_from_slice(&blob);
        Ok(to_sign)
    }
}

/// Public key authentication with a key file: with its certificate first when there is one,
/// then the bare key (a server that does not trust the CA may still list the key).
async fn key_auth(
    handle: &mut Handle<ClientHandler>,
    user: &str,
    key: PrivateKey,
    cert: Option<Certificate>,
    ask: &Asker<'_>,
) -> AppResult<()> {
    let sk = crate::fido::SkKey::from_private(&key).map(Arc::new);
    let key = Arc::new(key);
    let mut signer = KeySigner { key: key.clone(), sk: sk.clone(), waiting: ask.waiting, error: None };
    let sk_err = |t: &KeySigner, e: russh::AgentAuthError| match t.error.clone() {
        Some(m) => AppError::Ssh(m),
        None => AppError::Ssh(e.to_string()),
    };
    let rsa = matches!(key.algorithm(), russh::keys::Algorithm::Rsa { .. });
    let hash = if rsa { handle.best_supported_rsa_hash().await?.flatten() } else { None };
    let mut cert_problem = None;
    if let Some(cert) = cert {
        cert_problem = certificate_problem(&cert);
        // rsa-sha2-256/512-cert when the key is RSA (OpenSSH refuses the SHA-1 "ssh-rsa-cert")
        let r = handle.authenticate_certificate_with(user, cert, hash, &mut signer).await;
        match r.map_err(|e| sk_err(&signer, e))? {
            AuthResult::Success => return Ok(()),
            AuthResult::Failure { remaining_methods, partial_success: true } => {
                return second_factor(handle, user, &remaining_methods, None, ask).await;
            }
            AuthResult::Failure { .. } => {}
        }
    }
    let r = match sk {
        Some(_) => handle.authenticate_publickey_with(user, key.public_key().clone(), None, &mut signer).await.map_err(|e| sk_err(&signer, e))?,
        None => handle.authenticate_publickey(user, PrivateKeyWithHashAlg::new(key, hash)).await?,
    };
    match r {
        AuthResult::Success => Ok(()),
        AuthResult::Failure { remaining_methods, partial_success: true } => second_factor(handle, user, &remaining_methods, None, ask).await,
        AuthResult::Failure { .. } => Err(match cert_problem {
            Some(m) => AppError::Ssh(tr!("authentification refusée : {m}", "authentication refused: {m}")),
            None => AppError::AuthFailed,
        }),
    }
}

/// The first method was accepted but the server wants another one (sshd
/// `AuthenticationMethods publickey,keyboard-interactive`…).
async fn second_factor(
    handle: &mut Handle<ClientHandler>,
    user: &str,
    remaining: &MethodSet,
    password: Option<&str>,
    ask: &Asker<'_>,
) -> AppResult<()> {
    if remaining.contains(&MethodKind::KeyboardInteractive) {
        return keyboard_interactive(handle, user, password, ask).await;
    }
    if let Some(password) = password
        && remaining.contains(&MethodKind::Password)
        && handle.authenticate_password(user, password).await?.success()
    {
        return Ok(());
    }
    let names: Vec<&str> = remaining.iter().map(<&str>::from).collect();
    Err(AppError::Ssh(tr!("le serveur exige une seconde méthode d'authentification non prise en charge ({})", "the server requires a second authentication method that is not supported ({})", names.join(", "))))
}

/// A hidden prompt asking for the account password (answered with the saved one).
pub(super) fn is_password_prompt(text: &str) -> bool {
    let t = text.to_lowercase();
    ["password", "mot de passe", "passwort", "contraseña", "senha", "wachtwoord", "parola"].iter().any(|w| t.contains(w))
        && !["one-time", "one time", "otp", "verification", "token", "code", "pin"].iter().any(|w| t.contains(w))
}

/// Which prompts the saved password answers (None: one of them asks for it a second
/// time, i.e. the password was refused).
pub(super) fn auto_answers(prompts: &[(String, bool)], password: Option<&str>, password_used: bool) -> Option<Vec<Option<String>>> {
    let mut out = Vec::with_capacity(prompts.len());
    for (text, echo) in prompts {
        match password {
            Some(pw) if !echo && is_password_prompt(text) => {
                if password_used {
                    return None;
                }
                out.push(Some(pw.to_string()));
            }
            _ => out.push(None),
        }
    }
    Some(out)
}

async fn keyboard_interactive(
    handle: &mut Handle<ClientHandler>,
    user: &str,
    password: Option<&str>,
    ask: &Asker<'_>,
) -> AppResult<()> {
    use russh::client::KeyboardInteractiveAuthResponse as R;
    let mut resp = handle.authenticate_keyboard_interactive_start(user, None).await?;
    let mut password_used = false;
    for _ in 0..8 {
        let (name, instructions, prompts) = match resp {
            R::Success => return Ok(()),
            R::Failure { .. } => return Err(AppError::AuthFailed),
            R::InfoRequest { name, instructions, prompts } => (name, instructions, prompts),
        };
        let prompts: Vec<(String, bool)> = prompts.into_iter().map(|p| (p.prompt, p.echo)).collect();
        let Some(prompter) = ask.prompter.as_ref() else {
            // no one to ask: every hidden prompt gets the password (previous behaviour)
            let answers =
                prompts.iter().map(|(_, echo)| if *echo { String::new() } else { password.unwrap_or_default().to_string() }).collect();
            resp = handle.authenticate_keyboard_interactive_respond(answers).await?;
            continue;
        };
        let Some(auto) = auto_answers(&prompts, password, password_used) else {
            return Err(AppError::AuthFailed);
        };
        password_used |= auto.iter().any(Option::is_some);
        let open: Vec<AuthPromptText> = prompts
            .iter()
            .zip(&auto)
            .filter(|(_, a)| a.is_none())
            .map(|((text, echo), _)| AuthPromptText { text: text.trim().to_string(), echo: *echo })
            .collect();
        let mut typed = if open.is_empty() {
            Vec::new().into_iter()
        } else {
            let question = AuthQuestion {
                host: ask.host.to_string(),
                user: ask.user.to_string(),
                name: name.trim().to_string(),
                instructions: instructions.trim().to_string(),
                prompts: open,
            };
            ask.waiting.asking.store(true, std::sync::atomic::Ordering::SeqCst);
            let answer = prompter(question).await;
            *ask.waiting.since.lock().unwrap_or_else(|e| e.into_inner()) = std::time::Instant::now();
            ask.waiting.asking.store(false, std::sync::atomic::Ordering::SeqCst);
            match answer {
                Some(a) => a.into_iter(),
                None => return Err(AppError::Conn(tr!("authentification annulée", "authentication cancelled"))),
            }
        };
        let answers = auto.into_iter().map(|a| a.unwrap_or_else(|| typed.next().unwrap_or_default())).collect();
        resp = handle.authenticate_keyboard_interactive_respond(answers).await?;
    }
    Err(AppError::AuthFailed)
}
