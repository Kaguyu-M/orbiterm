//! OpenSSH client configuration (`~/.ssh/config`), resolved for each host the way `ssh`
//! does it, so that a host behaves in Orbiterm as it does on the command line:
//!
//! - every `Host` / `Match` block whose patterns match the name applies, in file order, and
//!   the first value obtained for an option wins (`Host *` at the top therefore overrides
//!   what follows, as in OpenSSH);
//! - patterns: `*`, `?`, negation `!`; `Match all`, `Match host` / `originalhost`; other
//!   `Match` criteria (exec, user, localuser…) cannot be evaluated: their block is skipped;
//! - `Include` (relative to `~/.ssh`, `*` / `?` in the file name), nested up to 16 levels;
//! - tokens `%h %d %u %r %%` and `~` in `HostName` / `IdentityFile`;
//! - `ProxyJump` chains whose hops are aliases of other hosts (resolved with their own
//!   HostName / User / Port / ProxyJump), and `ProxyCommand ssh -W %h:%p host`.
//!
//! Used by the import (copies) and by the live view of the file in the session tree.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::config::{AuthMethod, Forward, ForwardKind, Session};

/// Folder of the session tree that shows the hosts of `~/.ssh/config` (not saved).
pub const LINKED_FOLDER: &str = "f-sshcfg";
/// Id prefix of those sessions: `sshcfg-<alias>`.
pub const LINKED_PREFIX: &str = "sshcfg-";
pub const LINKED_NAME: &str = "OpenSSH (~/.ssh/config)";

const MAX_INCLUDE_DEPTH: usize = 16;

/// Patterns of a block.
#[derive(Debug, Clone)]
enum Cond {
    /// `Host` patterns, or `Match host` / `originalhost`
    Patterns(Vec<String>),
    /// lines before the first block, `Match all`
    All,
    /// a `Match` criterion Orbiterm cannot evaluate
    Never,
}

#[derive(Debug, Clone)]
struct Block {
    cond: Cond,
    /// (lower-case keyword, value)
    opts: Vec<(String, String)>,
}

/// A parsed configuration.
#[derive(Debug, Default, Clone)]
pub struct SshConfig {
    blocks: Vec<Block>,
    /// concrete host names (no wildcard), in order of appearance
    aliases: Vec<String>,
    home: PathBuf,
    /// every file and folder read (with its modification time), to notice changes
    pub sources: Vec<(PathBuf, Option<SystemTime>)>,
}

/// Options of one host after resolution.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Resolved {
    pub hostname: String,
    pub user: String,
    pub port: u16,
    pub identity: Option<String>,
    /// CertificateFile (OpenSSH certificate of the identity)
    pub certificate: Option<String>,
    pub proxy_jump: Vec<crate::jumpchain::Hop>,
    /// IdentityFile of each jump host (same order)
    pub jump_identities: Vec<Option<String>>,
    pub forwards: Vec<Forward>,
    pub x11: bool,
    pub compression: bool,
    pub agent_forward: bool,
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Splits `Keyword value`, `Keyword=value`, `Keyword = "value"`.
fn split_line(line: &str) -> Option<(String, String)> {
    let l = line.trim();
    if l.is_empty() || l.starts_with('#') {
        return None;
    }
    let i = l.find(|c: char| c.is_whitespace() || c == '=')?;
    let key = l[..i].to_ascii_lowercase();
    let rest = l[i..].trim_start();
    let rest = rest.strip_prefix('=').unwrap_or(rest).trim();
    Some((key, rest.to_string()))
}

/// Arguments of a value: separated by spaces, "quoted" ones kept whole.
fn args(v: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in v.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `*` and `?` wildcards, case-insensitive (host names).
fn wildcard(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0usize, 0usize, None::<usize>, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// OpenSSH rule: one positive pattern matches and no negated one does. A pattern may be a
/// comma-separated list (`Match host a,b`).
fn patterns_match(patterns: &[String], name: &str) -> bool {
    let mut yes = false;
    for p in patterns.iter().flat_map(|p| p.split(',')) {
        if let Some(neg) = p.strip_prefix('!') {
            if wildcard(neg, name) {
                return false;
            }
        } else if wildcard(p, name) {
            yes = true;
        }
    }
    yes
}

fn local_user() -> String {
    std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default()
}

impl SshConfig {
    /// Reads `path` (and what it includes). A missing file gives an empty configuration.
    pub fn load(path: &Path, home: &Path) -> SshConfig {
        let mut c = SshConfig { home: home.to_path_buf(), ..Default::default() };
        c.blocks.push(Block { cond: Cond::All, opts: vec![] });
        c.sources.push((path.to_path_buf(), mtime(path)));
        if let Ok(bytes) = std::fs::read(path) {
            c.feed(&String::from_utf8_lossy(&bytes), 0);
        }
        c
    }

    /// Parses `text` (Include read from the disk, relative to `home/.ssh`).
    pub fn parse(text: &str, home: &Path) -> SshConfig {
        let mut c = SshConfig { home: home.to_path_buf(), ..Default::default() };
        c.blocks.push(Block { cond: Cond::All, opts: vec![] });
        c.feed(text, 0);
        c
    }

    /// Whether one of the files read changed since (or appeared, or disappeared).
    pub fn changed(&self) -> bool {
        self.sources.iter().any(|(p, t)| mtime(p) != *t)
    }

    fn feed(&mut self, text: &str, depth: usize) {
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((key, value)) = split_line(line) else { continue };
            match key.as_str() {
                "host" => {
                    let pats = args(&value);
                    for p in &pats {
                        if !p.contains(['*', '?', '!', ',']) && !p.is_empty() && !self.aliases.iter().any(|a| a == p) {
                            self.aliases.push(p.clone());
                        }
                    }
                    self.blocks.push(Block { cond: Cond::Patterns(pats), opts: vec![] });
                }
                "match" => {
                    let a = args(&value);
                    let cond = match a.first().map(|s| s.to_ascii_lowercase()).as_deref() {
                        Some("all") if a.len() == 1 => Cond::All,
                        Some("host") | Some("originalhost") if a.len() == 2 => Cond::Patterns(vec![a[1].clone()]),
                        _ => Cond::Never,
                    };
                    self.blocks.push(Block { cond, opts: vec![] });
                }
                "include" if depth < MAX_INCLUDE_DEPTH => {
                    for pat in args(&value) {
                        for file in self.include_files(&pat) {
                            self.sources.push((file.clone(), mtime(&file)));
                            if let Ok(bytes) = std::fs::read(&file) {
                                self.feed(&String::from_utf8_lossy(&bytes), depth + 1);
                            }
                        }
                    }
                }
                _ => {
                    if let Some(b) = self.blocks.last_mut() {
                        b.opts.push((key, value));
                    }
                }
            }
        }
    }

    /// Files named by an `Include` argument, sorted (the folder is watched for new files).
    fn include_files(&mut self, pat: &str) -> Vec<PathBuf> {
        let expanded = expand_home(pat, &self.home);
        let path = PathBuf::from(&expanded);
        let path = if path.is_absolute() { path } else { self.home.join(".ssh").join(path) };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !name.contains(['*', '?']) {
            return vec![path];
        }
        let Some(dir) = path.parent().map(Path::to_path_buf) else { return vec![] };
        self.sources.push((dir.clone(), mtime(&dir)));
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.filter_map(Result::ok)
                    .filter(|e| e.path().is_file() && wildcard(&name, &e.file_name().to_string_lossy()))
                    .map(|e| e.path())
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        files
    }

    /// Concrete host names (in order), the ones a session can be made of.
    pub fn aliases(&self) -> &[String] {
        &self.aliases
    }

    /// Options of `name` (first value wins; forwards accumulate).
    pub fn resolve(&self, name: &str) -> Resolved {
        self.resolve_depth(name, 0)
    }

    fn resolve_depth(&self, name: &str, depth: usize) -> Resolved {
        let mut first: std::collections::HashMap<String, String> = Default::default();
        let mut forwards = Vec::new();
        for b in &self.blocks {
            let applies = match &b.cond {
                Cond::All => true,
                Cond::Never => false,
                Cond::Patterns(p) => patterns_match(p, name),
            };
            if !applies {
                continue;
            }
            for (k, v) in &b.opts {
                match k.as_str() {
                    "localforward" => forwards.extend(forward(ForwardKind::Local, v)),
                    "remoteforward" => forwards.extend(forward(ForwardKind::Remote, v)),
                    "dynamicforward" => forwards.extend(forward(ForwardKind::Dynamic, v)),
                    _ => {
                        first.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
            }
        }
        let get = |k: &str| first.get(k).map(|v| v.trim_matches('"').to_string()).filter(|v| !v.is_empty());
        let yes = |k: &str| get(k).is_some_and(|v| v.eq_ignore_ascii_case("yes"));
        let hostname = get("hostname").map(|h| percent(&h, name, "", "", &self.home)).unwrap_or_else(|| name.to_string());
        let user = get("user").unwrap_or_else(local_user);
        let port = get("port").and_then(|p| p.parse().ok()).unwrap_or(22);
        let identity = get("identityfile")
            .filter(|f| !f.eq_ignore_ascii_case("none"))
            .map(|f| percent(&expand_home(&f, &self.home), &hostname, &user, &local_user(), &self.home));
        let certificate = get("certificatefile")
            .filter(|f| !f.eq_ignore_ascii_case("none"))
            .map(|f| percent(&expand_home(&f, &self.home), &hostname, &user, &local_user(), &self.home));
        let mut proxy_jump = Vec::new();
        let mut jump_identities = Vec::new();
        if depth < MAX_INCLUDE_DEPTH {
            let spec = get("proxyjump")
                .filter(|v| !v.eq_ignore_ascii_case("none"))
                .or_else(|| get("proxycommand").and_then(|c| proxy_command_jump(&c)));
            if let Some(spec) = spec {
                for item in spec.split(',') {
                    for (h, key) in self.hop(item, depth) {
                        proxy_jump.push(h);
                        jump_identities.push(key);
                    }
                }
            }
        }
        Resolved {
            hostname,
            user,
            port,
            identity,
            certificate,
            proxy_jump,
            jump_identities,
            forwards,
            x11: yes("forwardx11"),
            compression: yes("compression"),
            agent_forward: yes("forwardagent"),
        }
    }

    /// One `ProxyJump` element, its host resolved as a host of this file (with its own
    /// jump hosts in front of it). What the element says itself wins.
    fn hop(&self, item: &str, depth: usize) -> Vec<(crate::jumpchain::Hop, Option<String>)> {
        let Ok(mut parsed) = crate::jumpchain::parse(item, "", 0) else { return vec![] };
        let Some(h) = parsed.pop() else { return vec![] };
        let r = self.resolve_depth(&h.host, depth + 1);
        let mut out: Vec<_> = r.proxy_jump.into_iter().zip(r.jump_identities).collect();
        out.push((
            crate::jumpchain::Hop {
                user: if h.user.is_empty() { r.user } else { h.user },
                host: r.hostname,
                port: if h.port == 0 { r.port } else { h.port },
            },
            r.identity,
        ));
        out
    }

    /// The session of host `alias` (empty id and folder: set by the caller).
    pub fn session(&self, alias: &str) -> Session {
        let r = self.resolve(alias);
        let mut extra = std::collections::BTreeMap::new();
        if !r.proxy_jump.is_empty() {
            extra.insert("jump_host".to_string(), crate::jumpchain::format(&r.proxy_jump));
            // one key for every hop when they all name the same one
            let keys = &r.jump_identities;
            if let Some(Some(k)) = keys.first()
                && keys.iter().all(|x| x.as_deref() == Some(k.as_str()))
            {
                extra.insert("jump_key".to_string(), k.clone());
            }
        }
        if let Some(c) = &r.certificate {
            extra.insert("ssh_cert".to_string(), c.clone());
        }
        if r.x11 {
            extra.insert("x11".to_string(), "1".to_string());
        }
        if r.compression {
            extra.insert("compression".to_string(), "1".to_string());
        }
        if r.agent_forward {
            extra.insert("agent_forward".to_string(), "1".to_string());
        }
        Session {
            id: String::new(),
            name: alias.to_string(),
            folder: String::new(),
            kind: "ssh".into(),
            host: r.hostname,
            port: r.port,
            username: r.user,
            auth: if r.identity.is_some() { AuthMethod::Key } else { AuthMethod::Password },
            key_path: r.identity.unwrap_or_default(),
            remember_password: true,
            sftp_enabled: true,
            terminal: Default::default(),
            extra,
            forwards: r.forwards,
        }
    }

    /// Sessions of the live view: one per host, ids `sshcfg-<alias>` in the linked folder.
    pub fn linked_sessions(&self) -> Vec<Session> {
        self.aliases
            .iter()
            .map(|a| {
                let mut s = self.session(a);
                s.id = format!("{LINKED_PREFIX}{a}");
                s.folder = LINKED_FOLDER.to_string();
                s
            })
            .collect()
    }
}

/// `~/x` → home/x
fn expand_home(p: &str, home: &Path) -> String {
    match p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        Some(rest) => home.join(rest).to_string_lossy().into_owned(),
        None if p == "~" => home.to_string_lossy().into_owned(),
        None => p.to_string(),
    }
}

/// `%h` host, `%r` remote user, `%u` local user, `%d` home folder, `%%` percent sign.
fn percent(v: &str, host: &str, ruser: &str, luser: &str, home: &Path) -> String {
    let mut out = String::new();
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('h') => out.push_str(host),
            Some('r') => out.push_str(ruser),
            Some('u') => out.push_str(luser),
            Some('d') => out.push_str(&home.to_string_lossy()),
            Some('%') => out.push('%'),
            Some(o) => {
                out.push('%');
                out.push(o);
            }
            None => out.push('%'),
        }
    }
    out
}

/// `ProxyCommand ssh [-q] [-l user] [-p port] -W %h:%p [user@]host` → the jump host.
fn proxy_command_jump(cmd: &str) -> Option<String> {
    let a = args(cmd);
    let prog = a.first()?.to_ascii_lowercase();
    let prog = prog.rsplit(['/', '\\']).next().unwrap_or(&prog);
    if prog != "ssh" && prog != "ssh.exe" {
        return None;
    }
    let (mut user, mut port, mut host, mut w) = (None, None, None, false);
    let mut i = 1;
    while i < a.len() {
        match a[i].as_str() {
            "-W" => {
                w = a.get(i + 1).is_some_and(|t| t == "%h:%p" || t == "[%h]:%p");
                i += 1;
            }
            "-l" => {
                user = a.get(i + 1).cloned();
                i += 1;
            }
            "-p" => {
                port = a.get(i + 1).cloned();
                i += 1;
            }
            // options with an argument that do not change the hop
            "-i" | "-F" | "-o" | "-J" | "-c" | "-m" | "-b" | "-E" => i += 1,
            s if s.starts_with('-') => {}
            s => host = Some(s.to_string()),
        }
        i += 1;
    }
    if !w {
        return None;
    }
    let host = host?;
    let mut spec = match user {
        Some(u) if !host.contains('@') => format!("{u}@{host}"),
        _ => host,
    };
    if let Some(p) = port {
        spec = format!("{spec}:{p}");
    }
    Some(spec)
}

/// `[bind:]port`
fn split_bind(s: &str) -> Option<(String, u16)> {
    match s.rsplit_once(':') {
        Some((h, p)) => Some((h.trim_matches(['[', ']']).to_string(), p.parse().ok()?)),
        None => Some((String::new(), s.parse().ok()?)),
    }
}

fn forward(kind: ForwardKind, value: &str) -> Option<Forward> {
    let a = args(value);
    let (bind_host, bind_port) = split_bind(a.first()?)?;
    let (dest_host, dest_port) = match kind {
        ForwardKind::Dynamic => (String::new(), 0),
        _ => {
            let (h, p) = a.get(1)?.rsplit_once(':')?;
            (h.trim_matches(['[', ']']).to_string(), p.parse().ok()?)
        }
    };
    Some(Forward { kind, bind_host, bind_port, dest_host, dest_port })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jumpchain::Hop;

    fn hop(user: &str, host: &str, port: u16) -> Hop {
        Hop { user: user.into(), host: host.into(), port }
    }

    #[test]
    fn wildcards_and_negation() {
        assert!(wildcard("*", "x") && wildcard("web?", "web1") && wildcard("*.EXEMPLE.org", "a.exemple.org"));
        assert!(!wildcard("web?", "web12") && !wildcard("a*b", "ac") && wildcard("a*b*c", "aXbYc"));
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(patterns_match(&p(&["*.lan", "!nas.lan"]), "pc.lan"));
        assert!(!patterns_match(&p(&["*.lan", "!nas.lan"]), "nas.lan"));
        assert!(!patterns_match(&p(&["!nas.lan"]), "pc.lan"), "only negations never match");
        assert!(patterns_match(&p(&["a,b"]), "b"));
    }

    #[test]
    fn first_value_wins_in_file_order() {
        let text = "\
# commentaire
User global
Host web web2
  HostName %h.example.com
  User deploy
  Port 2200
  IdentityFile ~/.ssh/id_ed25519
  CertificateFile ~/.ssh/id_ed25519-%r-cert.pub
  ForwardX11 yes
  LocalForward 8080 localhost:80
Host *.example.com web*
  User ignored
  Port 1
  DynamicForward 1080
Host=db
  HostName=10.0.0.9
  Port = \"2201\"
Match exec \"true\"
  User never
Host *
  Compression yes
  User toutlemonde
";
        let c = SshConfig::parse(text, Path::new("/home/moi"));
        assert_eq!(c.aliases(), ["web", "web2", "db"]);
        let w = c.resolve("web2");
        // the lines before any Host apply to every host and come first
        assert_eq!((w.hostname.as_str(), w.user.as_str(), w.port), ("web2.example.com", "global", 2200));
        assert_eq!(w.identity.as_deref().map(|p| p.replace('\\', "/")), Some("/home/moi/.ssh/id_ed25519".into()));
        assert_eq!(w.certificate.as_deref().map(|p| p.replace('\\', "/")), Some("/home/moi/.ssh/id_ed25519-global-cert.pub".into()));
        assert_eq!(c.session("web2").extra.get("ssh_cert").map(|p| p.replace('\\', "/")), Some("/home/moi/.ssh/id_ed25519-global-cert.pub".into()));
        assert!(c.resolve("db").certificate.is_none());
        assert!(w.x11 && w.compression && !w.agent_forward);
        assert_eq!(w.forwards.len(), 2, "forwards of every matching block accumulate");
        let d = c.resolve("db");
        assert_eq!((d.hostname.as_str(), d.port, d.user.as_str()), ("10.0.0.9", 2201, "global"));
        // a Match criterion that cannot be evaluated is skipped
        assert_ne!(d.user, "never");
    }

    #[test]
    fn host_star_first_overrides_like_openssh() {
        let c = SshConfig::parse("Host *\n  User tous\nHost a\n  User propre\n  HostName 1.2.3.4\n", Path::new("/h"));
        let a = c.resolve("a");
        assert_eq!((a.user.as_str(), a.hostname.as_str()), ("tous", "1.2.3.4"));
    }

    #[test]
    fn proxy_jump_aliases_are_resolved_recursively() {
        let text = "\
Host bastion
  HostName bastion.exemple.org
  User admin
  Port 2222
  IdentityFile ~/.ssh/cle_rebond
Host interne
  HostName 10.1.0.5
  User ops
  ProxyJump bastion
  IdentityFile ~/.ssh/cle_rebond
Host cible
  HostName 10.2.0.9
  User root
  ProxyJump interne,root@[fd00::7]:2022
Host direct
  ProxyJump none
Host viacmd
  ProxyCommand ssh -q -W %h:%p -l gw -p 2200 passerelle.lan
Host boucle
  ProxyJump boucle
";
        let c = SshConfig::parse(text, Path::new("/home/moi"));
        let r = c.resolve("cible");
        assert_eq!(
            r.proxy_jump,
            vec![hop("admin", "bastion.exemple.org", 2222), hop("ops", "10.1.0.5", 22), hop("root", "fd00::7", 2022)]
        );
        let s = c.session("cible");
        assert_eq!(s.opt("jump_host"), "admin@bastion.exemple.org:2222,ops@10.1.0.5,root@[fd00::7]:2022");
        assert_eq!(s.opt("jump_key"), "", "the IPv6 hop has no key: no common key");
        let s = c.session("interne");
        assert_eq!(s.opt("jump_host"), "admin@bastion.exemple.org:2222");
        assert_eq!(s.opt("jump_key").replace('\\', "/"), "/home/moi/.ssh/cle_rebond");
        assert!(c.resolve("direct").proxy_jump.is_empty());
        assert_eq!(c.resolve("viacmd").proxy_jump, vec![hop("gw", "passerelle.lan", 2200)]);
        // a host that jumps through itself does not loop forever
        assert!(c.resolve("boucle").proxy_jump.len() <= MAX_INCLUDE_DEPTH + 1);
    }

    #[test]
    fn tokens_and_quotes() {
        let c = SshConfig::parse(
            "Host x\n  HostName %h.lan\n  User \"jean dupont\"\n  IdentityFile \"%d/cles/%r@%h\"\n",
            Path::new("/home/moi"),
        );
        let r = c.resolve("x");
        assert_eq!(r.user, "jean dupont");
        assert_eq!(r.identity.unwrap().replace('\\', "/"), "/home/moi/cles/jean dupont@x.lan");
        assert_eq!(percent("100%% %z", "h", "", "", Path::new("/")), "100% %z");
        assert_eq!(proxy_command_jump("nc %h %p"), None);
        assert_eq!(proxy_command_jump("/usr/bin/ssh -W %h:%p moi@gw"), Some("moi@gw".into()));
    }

    #[test]
    fn includes_globs_and_changes() {
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        std::fs::create_dir_all(ssh.join("config.d")).unwrap();
        std::fs::write(ssh.join("config.d/b.conf"), "Host deux\n  HostName 10.0.0.2\n").unwrap();
        std::fs::write(ssh.join("config.d/a.conf"), "Host un\n  HostName 10.0.0.1\n  Include boucle\n").unwrap();
        std::fs::write(ssh.join("config.d/ignore.txt"), "Host jamais\n").unwrap();
        // a file that includes itself: stopped by the depth limit
        std::fs::write(ssh.join("boucle"), "Include boucle\n").unwrap();
        let main = ssh.join("config");
        std::fs::write(&main, "\u{feff}Include config.d/*.conf\nHost zero\n  HostName 10.0.0.9\n").unwrap();
        let c = SshConfig::load(&main, home.path());
        assert_eq!(c.aliases(), ["un", "deux", "zero"], "included files in name order");
        assert_eq!(c.resolve("deux").hostname, "10.0.0.2");
        assert!(!c.changed());
        // a new file in the included folder is noticed (the folder is watched)
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(ssh.join("config.d/c.conf"), "Host trois\n").unwrap();
        assert!(c.changed());
        let c = SshConfig::load(&main, home.path());
        assert_eq!(c.aliases(), ["un", "deux", "trois", "zero"]);
        std::fs::remove_file(&main).unwrap();
        assert!(c.changed(), "a deleted file is a change");
        let empty = SshConfig::load(&main, home.path());
        assert!(empty.aliases().is_empty() && !empty.changed());
    }

    #[test]
    fn linked_sessions_ids() {
        let c = SshConfig::parse("Host a b\n  User u\n  IdentityFile ~/.ssh/k\n  ForwardAgent yes\n", Path::new("/h"));
        let s = c.linked_sessions();
        assert_eq!(s.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["sshcfg-a", "sshcfg-b"]);
        assert!(s.iter().all(|s| s.folder == LINKED_FOLDER && s.auth == AuthMethod::Key && s.opt_bool("agent_forward")));
    }
}
