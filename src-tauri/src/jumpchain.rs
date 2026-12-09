//! Chain of SSH jump hosts, written like OpenSSH's `ProxyJump`:
//! `[ssh://][user@]host[:port]` separated by commas, in the order they are crossed
//! (`admin@bastion:2222,interne` = bastion first, then interne, then the target).
//!
//! The session's `jump_user` / `jump_port` are the defaults of the hops that do not give
//! their own. Passwords: the first hop under the keyring account `{id}#jump` (as before
//! chains existed), hop n° k ≥ 2 under `{id}#jump{k}`.

use crate::error::{AppError, AppResult};

/// Longest chain accepted (OpenSSH has no limit; beyond this it is surely a typo).
pub const MAX_HOPS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hop {
    pub user: String,
    pub host: String,
    pub port: u16,
}

impl Hop {
    /// `user@host` or `user@host:port`, `[v6]` between brackets.
    pub fn label(&self) -> String {
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        let at = if self.user.is_empty() { String::new() } else { format!("{}@", self.user) };
        match self.port {
            22 => format!("{at}{host}"),
            p => format!("{at}{host}:{p}"),
        }
    }
}

/// One element: `[ssh://][user@]host[:port]`; user / port None when not given.
fn parse_one(item: &str) -> Result<(Option<String>, String, Option<u16>), String> {
    let item = item.trim();
    let item = item.strip_prefix("ssh://").unwrap_or(item).trim_end_matches('/');
    if item.is_empty() {
        return Err("rebond vide (virgule en trop ?)".into());
    }
    if item.chars().any(char::is_whitespace) {
        return Err(tr!("« {item} » : espace interdit dans un rebond (séparez les rebonds par des virgules)", "“{item}”: no space allowed in a jump host (separate jump hosts with commas)"));
    }
    let (user, rest) = match item.rsplit_once('@') {
        Some((u, r)) if !u.is_empty() => (Some(u.to_string()), r),
        Some((_, r)) => (None, r),
        None => (None, item),
    };
    let bad_port = |p: &str| tr!("« {item} » : port « {p} » invalide", "“{item}”: invalid port “{p}”");
    let (host, port) = if let Some(v6) = rest.strip_prefix('[') {
        // [2001:db8::1] or [2001:db8::1]:2222
        let (h, after) = v6.split_once(']').ok_or_else(|| tr!("« {item} » : crochet fermant manquant", "“{item}”: missing closing bracket"))?;
        match after.strip_prefix(':') {
            Some(p) => (h.to_string(), Some(p.parse::<u16>().ok().filter(|p| *p > 0).ok_or_else(|| bad_port(p))?)),
            None if after.is_empty() => (h.to_string(), None),
            None => return Err(tr!("« {item} » : texte inattendu après l'adresse", "“{item}”: unexpected text after the address")),
        }
    } else if rest.matches(':').count() == 1 {
        let (h, p) = rest.split_once(':').unwrap_or((rest, ""));
        (h.to_string(), Some(p.parse::<u16>().ok().filter(|p| *p > 0).ok_or_else(|| bad_port(p))?))
    } else {
        // a bare IPv6 address (several colons) has no port
        (rest.to_string(), None)
    };
    if host.is_empty() {
        return Err(tr!("« {item} » : nom d'hôte manquant", "“{item}”: host name missing"));
    }
    Ok((user, host, port))
}

/// Parses a chain. `default_user` / `default_port` apply to the hops without their own.
pub fn parse(spec: &str, default_user: &str, default_port: u16) -> AppResult<Vec<Hop>> {
    let spec = spec.trim();
    if spec.is_empty() || spec.eq_ignore_ascii_case("none") {
        return Ok(vec![]);
    }
    let mut hops = Vec::new();
    for item in spec.split(',') {
        let (user, host, port) = parse_one(item).map_err(|e| AppError::Config(tr!("rebonds SSH : {e}", "SSH jump hosts: {e}")))?;
        hops.push(Hop {
            user: user.unwrap_or_else(|| default_user.to_string()),
            host,
            port: port.unwrap_or(default_port),
        });
    }
    if hops.len() > MAX_HOPS {
        return Err(AppError::Config(tr!("rebonds SSH : {} rebonds, {MAX_HOPS} au plus", "SSH jump hosts: {} jump hosts, {MAX_HOPS} at most", hops.len())));
    }
    Ok(hops)
}

/// Keyring account of the password of hop `index` (0-based) of session `id`.
pub fn hop_account(session_id: &str, index: usize) -> String {
    match index {
        0 => format!("{session_id}#jump"),
        i => format!("{session_id}#jump{}", i + 1),
    }
}

/// The chain written back (labels joined by commas).
pub fn format(hops: &[Hop]) -> String {
    hops.iter().map(Hop::label).collect::<Vec<_>>().join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(user: &str, host: &str, port: u16) -> Hop {
        Hop { user: user.into(), host: host.into(), port }
    }

    #[test]
    fn single_and_chains() {
        assert_eq!(parse("", "u", 22).unwrap(), vec![]);
        assert_eq!(parse("none", "u", 22).unwrap(), vec![]);
        assert_eq!(parse("bastion", "moi", 22).unwrap(), vec![h("moi", "bastion", 22)]);
        // the defaults (jump_user / jump_port) only fill what a hop does not say
        assert_eq!(parse("bastion", "moi", 2200).unwrap(), vec![h("moi", "bastion", 2200)]);
        assert_eq!(
            parse(" admin@bastion:2222 , interne,ssh://root@10.0.0.9:22/ ", "moi", 22).unwrap(),
            vec![h("admin", "bastion", 2222), h("moi", "interne", 22), h("root", "10.0.0.9", 22)]
        );
        // IPv6, with and without port; user names containing @ (domain accounts)
        assert_eq!(parse("[2001:db8::1]:2022,fe80::1", "u", 22).unwrap(), vec![h("u", "2001:db8::1", 2022), h("u", "fe80::1", 22)]);
        assert_eq!(parse("alice@corp@gw", "u", 22).unwrap(), vec![h("alice@corp", "gw", 22)]);
        assert_eq!(parse("@gw", "u", 22).unwrap(), vec![h("u", "gw", 22)]);
    }

    #[test]
    fn errors() {
        for bad in ["a,,b", "a,", "gw:0", "gw:99999", "gw:ssh", "user@", "a b", "[::1", "[::1]x", "@"] {
            assert!(parse(bad, "u", 22).is_err(), "{bad}");
        }
        let nine = ["h"; MAX_HOPS + 1].join(",");
        assert!(parse(&nine, "u", 22).is_err());
        assert_eq!(parse(&["h"; MAX_HOPS].join(","), "u", 22).unwrap().len(), MAX_HOPS);
    }

    #[test]
    fn labels_and_accounts() {
        let hops = parse("admin@bastion:2222,[::1]:22,interne", "", 22).unwrap();
        assert_eq!(format(&hops), "admin@bastion:2222,[::1],interne");
        assert_eq!(parse(&format(&hops), "", 22).unwrap(), hops);
        assert_eq!(hop_account("s-1", 0), "s-1#jump");
        assert_eq!(hop_account("s-1", 1), "s-1#jump2");
        assert_eq!(hop_account("s-1", 7), "s-1#jump8");
    }
}
