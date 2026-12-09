//! FIDO2 / U2F security keys (`sk-ssh-ed25519@openssh.com`, `sk-ecdsa-sha2-nistp256@openssh.com`).
//!
//! The private key file of such a key holds no secret: only the key handle the authenticator
//! gave when the key was made (`ssh-keygen -t ed25519-sk`). Signing asks the authenticator:
//!
//! - under Windows through the system's WebAuthn API (`webauthn.dll`, as Windows' own OpenSSH
//!   does): Windows shows its "touch your security key" / PIN window itself;
//! - elsewhere the key is used through the SSH agent (`ssh-add`), which signs with libfido2.
//!
//! What the authenticator signs is `SHA-256(application) ‖ flags ‖ counter ‖ SHA-256(message)`;
//! the SSH signature carries the raw signature, the flags and the counter.

use std::sync::RwLock;

use russh::keys::ssh_encoding::Encode;
use russh::keys::ssh_key::private::KeypairData;
use russh::keys::ssh_key::{Algorithm, Mpint, PublicKey, Signature};
use russh::keys::PrivateKey;

use crate::error::{AppError, AppResult};

/// Key flag: the user must touch the key (user presence).
pub const FLAG_USER_PRESENCE: u8 = 0x01;
/// Key flag: the user must also prove who they are (PIN, fingerprint).
pub const FLAG_USER_VERIFICATION: u8 = 0x04;

/// A security key loaded from its private key file.
#[derive(Clone)]
pub struct SkKey {
    pub public: PublicKey,
    pub application: String,
    pub key_handle: Vec<u8>,
    pub flags: u8,
}

impl SkKey {
    /// The security key behind `key`, None for an ordinary key.
    pub fn from_private(key: &PrivateKey) -> Option<SkKey> {
        let (application, key_handle, flags) = match key.key_data() {
            KeypairData::SkEd25519(k) => (k.public().application().to_string(), k.key_handle().to_vec(), k.flags()),
            KeypairData::SkEcdsaSha2NistP256(k) => (k.public().application().to_string(), k.key_handle().to_vec(), k.flags()),
            _ => return None,
        };
        Some(SkKey { public: key.public_key().clone(), application, key_handle, flags })
    }

    pub fn is_ed25519(&self) -> bool {
        self.public.algorithm() == Algorithm::SkEd25519
    }
}

/// True for the algorithms of security keys.
pub fn is_sk(alg: &Algorithm) -> bool {
    matches!(alg, Algorithm::SkEd25519 | Algorithm::SkEcdsaSha2NistP256)
}

/// What the authenticator is asked to sign.
pub struct Request<'a> {
    pub application: &'a str,
    pub key_handle: &'a [u8],
    pub flags: u8,
    pub ed25519: bool,
    /// the data to sign (hashed by the authenticator side as the "client data")
    pub message: &'a [u8],
}

/// The authenticator's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assertion {
    /// flags of the authenticator data (bit 0: user present, bit 2: user verified)
    pub flags: u8,
    pub counter: u32,
    /// raw Ed25519 signature (64 bytes), or the DER ECDSA signature
    pub signature: Vec<u8>,
}

impl Assertion {
    /// From WebAuthn authenticator data (rpIdHash 32 ‖ flags 1 ‖ counter 4 ‖ …).
    pub fn from_authenticator_data(auth_data: &[u8], signature: Vec<u8>) -> AppResult<Assertion> {
        if auth_data.len() < 37 {
            return Err(AppError::Ssh(tr!("réponse de la clé de sécurité trop courte", "security key answer too short")));
        }
        Ok(Assertion {
            flags: auth_data[32],
            counter: u32::from_be_bytes([auth_data[33], auth_data[34], auth_data[35], auth_data[36]]),
            signature,
        })
    }
}

type Authenticator = fn(&Request) -> AppResult<Assertion>;

/// Replaces the authenticator (tests: a software one).
static AUTHENTICATOR: RwLock<Option<Authenticator>> = RwLock::new(None);

#[doc(hidden)]
pub fn set_authenticator(f: Option<Authenticator>) {
    *AUTHENTICATOR.write().unwrap_or_else(|e| e.into_inner()) = f;
}

/// Asks the authenticator (blocking: the user has to touch the key).
pub fn assert(req: &Request) -> AppResult<Assertion> {
    if let Some(f) = *AUTHENTICATOR.read().unwrap_or_else(|e| e.into_inner()) {
        return f(req);
    }
    platform_assert(req)
}

#[cfg(windows)]
fn platform_assert(req: &Request) -> AppResult<Assertion> {
    windows::assert(req)
}

#[cfg(not(windows))]
fn platform_assert(_req: &Request) -> AppResult<Assertion> {
    Err(AppError::Ssh(
        tr!(
            "clé de sécurité FIDO2 : chargez-la dans l'agent SSH du système (ssh-add) et cochez « agent SSH » dans la session",
            "FIDO2 security key: load it into the system SSH agent (ssh-add) and tick “SSH agent” in the session"
        ),
    ))
}

/// `(r, s)` of a DER `SEQUENCE { INTEGER r, INTEGER s }`.
fn der_ecdsa(der: &[u8]) -> Option<(&[u8], &[u8])> {
    fn len(b: &[u8]) -> Option<(usize, &[u8])> {
        let (&first, rest) = b.split_first()?;
        if first < 0x80 {
            return Some((first as usize, rest));
        }
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 2 || rest.len() < n {
            return None;
        }
        let v = rest[..n].iter().fold(0usize, |a, &x| (a << 8) | x as usize);
        Some((v, &rest[n..]))
    }
    fn int(b: &[u8]) -> Option<(&[u8], &[u8])> {
        let (&tag, rest) = b.split_first()?;
        if tag != 0x02 {
            return None;
        }
        let (n, rest) = len(rest)?;
        (rest.len() >= n).then(|| (&rest[..n], &rest[n..]))
    }
    let (&tag, rest) = der.split_first()?;
    if tag != 0x30 {
        return None;
    }
    let (n, body) = len(rest)?;
    let body = body.get(..n)?;
    let (r, body) = int(body)?;
    let (s, _) = int(body)?;
    Some((r, s))
}

/// The SSH signature blob (`string alg ‖ string sig ‖ byte flags ‖ uint32 counter`).
pub fn ssh_signature(ed25519: bool, a: &Assertion) -> AppResult<Vec<u8>> {
    let bad = |e: &dyn std::fmt::Display| AppError::Ssh(tr!("signature de la clé de sécurité : {e}", "security key signature: {e}"));
    let (alg, mut data) = if ed25519 {
        if a.signature.len() != 64 {
            return Err(AppError::Ssh(tr!("signature Ed25519 de la clé de sécurité invalide", "invalid Ed25519 signature from the security key")));
        }
        (Algorithm::SkEd25519, a.signature.clone())
    } else {
        let (r, s) = der_ecdsa(&a.signature).ok_or_else(|| AppError::Ssh(tr!("signature ECDSA de la clé de sécurité invalide", "invalid ECDSA signature from the security key")))?;
        let trim = |v: &[u8]| -> Vec<u8> {
            let i = v.iter().position(|&b| b != 0).unwrap_or(v.len());
            v[i..].to_vec()
        };
        let mut inner = Vec::new();
        Mpint::from_positive_bytes(&trim(r)).encode(&mut inner).map_err(|e| bad(&e))?;
        Mpint::from_positive_bytes(&trim(s)).encode(&mut inner).map_err(|e| bad(&e))?;
        (Algorithm::SkEcdsaSha2NistP256, inner)
    };
    data.push(a.flags);
    data.extend_from_slice(&a.counter.to_be_bytes());
    let sig = Signature::new(alg, data).map_err(|e| bad(&e))?;
    let mut blob = Vec::new();
    sig.encode(&mut blob).map_err(|e| bad(&e))?;
    Ok(blob)
}

/// Signs `message` with the security key (blocking).
pub fn sign(key: &SkKey, message: &[u8]) -> AppResult<Vec<u8>> {
    let a = assert(&Request {
        application: &key.application,
        key_handle: &key.key_handle,
        flags: key.flags,
        ed25519: key.is_ed25519(),
        message,
    })?;
    if key.flags & FLAG_USER_PRESENCE != 0 && a.flags & FLAG_USER_PRESENCE == 0 {
        return Err(AppError::Ssh(tr!("la clé de sécurité n'a pas été touchée", "the security key was not touched")));
    }
    ssh_signature(key.is_ed25519(), &a)
}

#[cfg(windows)]
mod windows {
    use super::{Assertion, FLAG_USER_VERIFICATION, Request};
    use crate::error::{AppError, AppResult};
    use windows_sys::Win32::Networking::WindowsWebServices::*;

    /// HRESULT of a cancelled request (NTE_USER_CANCELLED) or of a closed window.
    const CANCELLED: [u32; 2] = [0x8009_0036, 0x8007_04C7];
    /// Windows keeps its "insert your security key" window open for as long as no key comes,
    /// whatever the timeout asked: the request is cancelled after this delay.
    const GIVE_UP: std::time::Duration = std::time::Duration::from_secs(90);

    pub fn assert(req: &Request) -> AppResult<Assertion> {
        // SAFETY: plain FFI calls into webauthn.dll; every buffer outlives the call and the
        // assertion returned is read, then freed with WebAuthNFreeAssertion.
        unsafe {
            if WebAuthNGetApiVersionNumber() < WEBAUTHN_API_VERSION_1 {
                return Err(AppError::Ssh(tr!("cette version de Windows ne gère pas les clés de sécurité (WebAuthn)", "this Windows version does not support security keys (WebAuthn)")));
            }
            let rp: Vec<u16> = req.application.encode_utf16().chain(std::iter::once(0)).collect();
            let mut message = req.message.to_vec();
            let client = WEBAUTHN_CLIENT_DATA {
                dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
                cbClientDataJSON: message.len() as u32,
                pbClientDataJSON: message.as_mut_ptr(),
                pwszHashAlgId: WEBAUTHN_HASH_ALGORITHM_SHA_256,
            };
            let mut handle = req.key_handle.to_vec();
            let mut cred = WEBAUTHN_CREDENTIAL {
                dwVersion: WEBAUTHN_CREDENTIAL_CURRENT_VERSION,
                cbId: handle.len() as u32,
                pbId: handle.as_mut_ptr(),
                pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY,
            };
            let mut cancel_id: windows_sys::core::GUID = std::mem::zeroed();
            let cancellable = WebAuthNGetCancellationId(&mut cancel_id) == 0;
            let mut opts = WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS {
                dwVersion: WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS_VERSION_3,
                dwTimeoutMilliseconds: GIVE_UP.as_millis() as u32,
                ..Default::default()
            };
            if cancellable {
                opts.pCancellationId = &mut cancel_id;
            }
            opts.CredentialList = WEBAUTHN_CREDENTIALS { cCredentials: 1, pCredentials: &mut cred };
            opts.dwAuthenticatorAttachment = WEBAUTHN_AUTHENTICATOR_ATTACHMENT_ANY;
            opts.dwUserVerificationRequirement = if req.flags & FLAG_USER_VERIFICATION != 0 {
                WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED
            } else {
                WEBAUTHN_USER_VERIFICATION_REQUIREMENT_DISCOURAGED
            };
            let hwnd = windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
            let mut out: *mut WEBAUTHN_ASSERTION = std::ptr::null_mut();
            // watchdog: cancels the request when nobody answered in time
            let (done, wait) = std::sync::mpsc::channel::<()>();
            let gave_up = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let watchdog = cancellable.then(|| {
                let gave_up = gave_up.clone();
                std::thread::spawn(move || {
                    if wait.recv_timeout(GIVE_UP) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                        gave_up.store(true, std::sync::atomic::Ordering::SeqCst);
                        // the id was given by WebAuthNGetCancellationId (inside the unsafe block above)
                        WebAuthNCancelCurrentOperation(&cancel_id);
                    }
                })
            });
            let hr = WebAuthNAuthenticatorGetAssertion(hwnd, rp.as_ptr(), &client, &opts, &mut out);
            let _ = done.send(());
            if let Some(w) = watchdog {
                let _ = w.join();
            }
            if hr != 0 || out.is_null() {
                if gave_up.load(std::sync::atomic::Ordering::SeqCst) {
                    return Err(AppError::Ssh(tr!("clé de sécurité : aucune réponse en {} s (clé absente ou pas touchée)", "security key: no answer in {} s (key missing or not touched)", GIVE_UP.as_secs())));
                }
                if CANCELLED.contains(&(hr as u32)) {
                    return Err(AppError::Ssh(tr!("clé de sécurité : demande annulée", "security key: request cancelled")));
                }
                let name = WebAuthNGetErrorName(hr);
                let name = if name.is_null() {
                    String::new()
                } else {
                    let n = (0..).take_while(|&i| *name.add(i) != 0).count();
                    String::from_utf16_lossy(std::slice::from_raw_parts(name, n))
                };
                return Err(AppError::Ssh(tr!("clé de sécurité : échec ({name} 0x{:08X})", "security key: failed ({name} 0x{:08X})", hr as u32)));
            }
            let a = &*out;
            let auth = std::slice::from_raw_parts(a.pbAuthenticatorData, a.cbAuthenticatorData as usize).to_vec();
            let sig = std::slice::from_raw_parts(a.pbSignature, a.cbSignature as usize).to_vec();
            WebAuthNFreeAssertion(out);
            Assertion::from_authenticator_data(&auth, sig)
        }
    }

    /// Version of the WebAuthn API of this Windows (0: none).
    pub fn api_version() -> u32 {
        // SAFETY: no argument
        unsafe { WebAuthNGetApiVersionNumber() }
    }
}

/// Version of the system's WebAuthn API (Windows), 0 elsewhere.
pub fn webauthn_version() -> u32 {
    #[cfg(windows)]
    {
        windows::api_version()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// A software authenticator for the tests: the key handle is the Ed25519 seed.
#[doc(hidden)]
pub mod soft {
    use super::*;
    use sha2::{Digest, Sha256};

    /// A security key file made in software (Ed25519, seed = key handle).
    pub fn key(seed: [u8; 32], application: &str, flags: u8, comment: &str) -> PrivateKey {
        let sk = ed25519_dalek::SigningKey::from_bytes(&seed);
        let public = russh::keys::ssh_key::public::Ed25519PublicKey(sk.verifying_key().to_bytes());
        let pair = russh::keys::ssh_key::private::SkEd25519::new(
            russh::keys::ssh_key::public::SkEd25519::new(public, application),
            flags,
            seed.to_vec(),
        )
        .expect("clé");
        PrivateKey::new(KeypairData::SkEd25519(pair), comment).expect("clé")
    }

    /// Signs as a touched authenticator would.
    pub fn authenticator(req: &Request) -> AppResult<Assertion> {
        let seed: [u8; 32] = req.key_handle.try_into().map_err(|_| AppError::Ssh("poignée inconnue".into()))?;
        let sk = ed25519_dalek::SigningKey::from_bytes(&seed);
        let flags = FLAG_USER_PRESENCE | (req.flags & FLAG_USER_VERIFICATION);
        let counter = 7u32;
        let mut signed = Sha256::digest(req.application.as_bytes()).to_vec();
        signed.push(flags);
        signed.extend_from_slice(&counter.to_be_bytes());
        signed.extend_from_slice(&Sha256::digest(req.message));
        use ed25519_dalek::Signer;
        Ok(Assertion { flags, counter, signature: sk.sign(&signed).to_bytes().to_vec() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::signature::Verifier;

    #[test]
    fn software_key_signature_verifies() {
        let key = soft::key([7; 32], "ssh:", FLAG_USER_PRESENCE, "fido@test");
        let sk = SkKey::from_private(&key).expect("clé de sécurité");
        assert_eq!(sk.application, "ssh:");
        assert!(sk.is_ed25519());
        let a = soft::authenticator(&Request {
            application: &sk.application,
            key_handle: &sk.key_handle,
            flags: sk.flags,
            ed25519: true,
            message: b"donnees",
        })
        .unwrap();
        let blob = ssh_signature(true, &a).unwrap();
        let sig = Signature::try_from(&blob[..]).unwrap();
        assert_eq!(sig.algorithm(), Algorithm::SkEd25519);
        Verifier::verify(key.public_key(), b"donnees", &sig).expect("signature valide");
        assert!(Verifier::verify(key.public_key(), b"autre", &sig).is_err());
        // the private file goes through the usual loader
        let text = key.to_openssh(russh::keys::ssh_key::LineEnding::LF).unwrap();
        let back = russh::keys::decode_secret_key(&text, None).unwrap();
        assert_eq!(SkKey::from_private(&back).unwrap().key_handle, vec![7; 32]);
        // an ordinary key is not one
        assert!(SkKey::from_private(&crate::keygen::generate("ed25519", "x").unwrap()).is_none());
    }

    #[test]
    fn ecdsa_der_is_converted() {
        // SEQUENCE { INTEGER 0x00 0x80 .. (33 bytes, leading zero), INTEGER 0x01 }
        let mut r = vec![0u8];
        r.extend([0x80; 32]);
        let mut der = vec![0x30, (2 + r.len() + 3) as u8, 0x02, r.len() as u8];
        der.extend(&r);
        der.extend([0x02, 0x01, 0x01]);
        let (rr, ss) = der_ecdsa(&der).unwrap();
        assert_eq!(rr.len(), 33);
        assert_eq!(ss, &[1]);
        let blob = ssh_signature(false, &Assertion { flags: 1, counter: 3, signature: der }).unwrap();
        let sig = Signature::try_from(&blob[..]).unwrap();
        assert_eq!(sig.algorithm(), Algorithm::SkEcdsaSha2NistP256);
        assert_eq!(&sig.as_bytes()[sig.as_bytes().len() - 5..], &[1, 0, 0, 0, 3]);
        assert!(der_ecdsa(&[0x30, 0x05, 0x02]).is_none());
    }

    #[test]
    fn authenticator_data_is_read() {
        let mut d = vec![0u8; 32];
        d.push(5);
        d.extend(258u32.to_be_bytes());
        let a = Assertion::from_authenticator_data(&d, vec![1]).unwrap();
        assert_eq!((a.flags, a.counter), (5, 258));
        assert!(Assertion::from_authenticator_data(&d[..36], vec![]).is_err());
    }
}
