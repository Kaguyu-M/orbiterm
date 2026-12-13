//! Server certificates, checked "trust on first use" (file `rdp_known_hosts`).

use super::*;

fn cert_line_host(host: &str, port: u16) -> String {
    format!("{}:{port}", host.to_ascii_lowercase())
}

pub fn cert_check(path: &Path, host: &str, port: u16, fingerprint: &str) -> HostKeyStatus {
    let want = cert_line_host(host, port);
    let Ok(text) = std::fs::read_to_string(path) else {
        return HostKeyStatus::Unknown;
    };
    for line in text.lines() {
        let mut p = line.split_whitespace();
        if p.next() == Some(want.as_str()) {
            return if p.next() == Some(fingerprint) { HostKeyStatus::Known } else { HostKeyStatus::Changed };
        }
    }
    HostKeyStatus::Unknown
}

pub fn cert_learn(path: &Path, host: &str, port: u16, fingerprint: &str) -> AppResult<()> {
    let want = cert_line_host(host, port);
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> =
        text.lines().filter(|l| l.split_whitespace().next() != Some(want.as_str())).map(str::to_string).collect();
    lines.push(format!("{want} {fingerprint}"));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, lines.join("\n") + "\n")?;
    Ok(())
}

pub fn fingerprint(public_key: &[u8]) -> String {
    use base64::Engine as _;
    format!("SHA256:{}", base64::engine::general_purpose::STANDARD_NO_PAD.encode(Sha256::digest(public_key)))
}

