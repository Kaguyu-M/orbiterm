//! Update from inside the application.
//!
//! Only the Windows installer can be replaced by the application itself: the new installer is
//! downloaded from the GitHub release, its SHA-256 is compared with the one published in
//! `SHA256SUMS.txt` of the same release, whose Ed25519 signature (`SHA256SUMS.txt.sig`, made by
//! the release workflow) is checked first against the key built into the application: someone
//! able to replace the files of a release still cannot get an installer of their own started.
//! Then the installer is started and Orbiterm closes. Every other
//! kind of installation (Scoop, portable zip, .deb, .rpm, Nix) is updated by its own tool:
//! the application only tells which command to run.

use serde::Serialize;

use crate::error::{AppError, AppResult};

const DOWNLOAD: &str = "https://github.com/Kaguyu-M/orbiterm/releases/download";

/// Public Ed25519 key (base64 of its 32 bytes) whose private half, the GitHub secret
/// `UPDATE_SIGNING_KEY`, signs `SHA256SUMS.txt` of every release.
// the in-app update exists on Windows only (elsewhere: read by the tests)
#[cfg_attr(not(windows), allow(dead_code))]
const SIGNING_KEY: &str = "LpsOkFW7Ngs0xlR+OAmcL6llGtt+NvZSq+4GoaDYhlA=";

/// Whether `sig_b64` (base64 Ed25519 signature) signs `data` with the key `key_b64`.
pub fn signed_by(data: &[u8], sig_b64: &str, key_b64: &str) -> bool {
    use base64::Engine;
    use ed25519_dalek::{Signature, VerifyingKey};
    let b64 = base64::engine::general_purpose::STANDARD;
    let (Ok(key), Ok(sig)) = (b64.decode(key_b64.trim()), b64.decode(sig_b64.trim())) else {
        return false;
    };
    let (Ok(key), Ok(sig)) = (<[u8; 32]>::try_from(key), <[u8; 64]>::try_from(sig)) else {
        return false;
    };
    let Ok(key) = VerifyingKey::from_bytes(&key) else {
        return false;
    };
    key.verify_strict(data, &Signature::from_bytes(&sig)).is_ok()
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UpdateMode {
    /// "installer" (updated by the application), "scoop", "portable", "deb", "rpm", "pacman",
    /// "nixos" (NixOS configuration), "nix-profile", "home-manager", "nix-run", "other"
    pub kind: &'static str,
    /// command to run when the application cannot update itself ("" = none to suggest)
    pub hint: String,
    /// what the command changes, e.g. the file of the NixOS configuration ("" = nothing to add)
    pub note: String,
}

/// What `mode_of` looks at on this computer (replaced in the tests).
pub struct Probe<'a> {
    pub exists: &'a dyn Fn(&str) -> bool,
    pub read: &'a dyn Fn(&str) -> Option<String>,
    /// files directly inside a folder (full paths)
    pub list: &'a dyn Fn(&str) -> Vec<String>,
    pub home: String,
    pub user: String,
}

/// How this copy of Orbiterm was installed, from the place of its executable; `latest` (the
/// version to install, when known) makes the commands exact, e.g. the tag of a NixOS archive.
pub fn mode(latest: Option<&str>) -> UpdateMode {
    let exe = std::env::current_exe().unwrap_or_default();
    let probe = Probe {
        exists: &|p| std::path::Path::new(p).exists(),
        read: &|p| std::fs::read_to_string(p).ok(),
        list: &|d| {
            std::fs::read_dir(d)
                .map(|r| r.flatten().map(|e| e.path().to_string_lossy().into_owned()).collect())
                .unwrap_or_default()
        },
        home: std::env::var("HOME").unwrap_or_default(),
        user: std::env::var("USER").unwrap_or_default(),
    };
    mode_of(&exe, &probe, latest.filter(|v| valid_version(v)))
}

fn m(kind: &'static str, hint: impl Into<String>, note: impl Into<String>) -> UpdateMode {
    UpdateMode { kind, hint: hint.into(), note: note.into() }
}

fn mode_of(exe: &std::path::Path, probe: &Probe, latest: Option<&str>) -> UpdateMode {
    let path = exe.to_string_lossy().replace('\\', "/").to_lowercase();
    let exists = probe.exists;
    if cfg!(windows) {
        if path.contains("/scoop/apps/") {
            return m("scoop", "scoop update orbiterm", "");
        }
        // the installer writes its uninstaller next to the program
        let uninstall = exe.with_file_name("uninstall.exe");
        if exists(&uninstall.to_string_lossy()) {
            return m("installer", "", "");
        }
        return m("portable", "", "");
    }
    if path.starts_with("/nix/store/") {
        return nix_mode(probe, latest);
    }
    if exists("/var/lib/dpkg/info/orbiterm.list") {
        return m("deb", "sudo apt update && sudo apt install --only-upgrade orbiterm", "");
    }
    if path.starts_with("/usr/") && (probe.list)("/var/lib/pacman/local").iter().any(|d| d.rsplit('/').next().is_some_and(|n| n.starts_with("orbiterm"))) {
        return m("pacman", "sudo pacman -Syu", "");
    }
    if path.starts_with("/usr/") && (exists("/usr/bin/dnf") || exists("/usr/bin/rpm")) {
        return m("rpm", "sudo dnf upgrade --refresh orbiterm", "");
    }
    m("other", "", "")
}

const ARCHIVE: &str = "kaguyu-m/orbiterm/archive/";

/// `nix`, with the features its subcommands (`nix profile`, `nix flake`, `nix run`) need when the
/// Nix configuration does not turn them on: NixOS leaves them off unless
/// `nix.settings.experimental-features` says otherwise.
fn nix_cmd(probe: &Probe) -> &'static str {
    let home = probe.home.trim_end_matches('/');
    let on = ["/etc/nix/nix.conf".to_string(), format!("{home}/.config/nix/nix.conf")].iter().any(|f| {
        (probe.read)(f).is_some_and(|t| {
            t.lines().any(|l| {
                let l = l.trim_start();
                (l.starts_with("experimental-features") || l.starts_with("extra-experimental-features")) && l.contains("nix-command") && l.contains("flakes")
            })
        })
    });
    if on {
        "nix"
    } else {
        "nix --extra-experimental-features 'nix-command flakes'"
    }
}

/// Nix: which tool put this copy here (profile, NixOS configuration, Home Manager, `nix run`).
fn nix_mode(probe: &Probe, latest: Option<&str>) -> UpdateMode {
    let home = probe.home.trim_end_matches('/');
    let in_profile = [format!("{home}/.nix-profile/manifest.json"), format!("{home}/.local/state/nix/profile/manifest.json")]
        .iter()
        .any(|f| (probe.read)(f).is_some_and(|t| t.contains("orbiterm")));
    let nix = nix_cmd(probe);
    if in_profile {
        return m("nix-profile", format!("{nix} profile upgrade orbiterm"), "");
    }
    let system = (probe.exists)("/run/current-system/sw/bin/orbiterm") || (probe.exists)(&format!("/etc/profiles/per-user/{}/bin/orbiterm", probe.user));
    if system {
        return nixos_mode(probe, latest);
    }
    if (probe.exists)(&format!("{home}/.nix-profile/bin/orbiterm")) || (probe.exists)(&format!("{home}/.local/state/nix/profile/bin/orbiterm")) {
        return m(
            "home-manager",
            format!("{nix} flake update orbiterm && home-manager switch"),
            tr!(
                "dans le dossier de votre configuration Home Manager (sans flake : home-manager switch suffit si elle suit la branche main)",
                "in the folder of your Home Manager configuration (without a flake: home-manager switch is enough if it follows the main branch)"
            ),
        );
    }
    m("nix-run", format!("{nix} run --refresh github:Kaguyu-M/orbiterm"), "")
}

/// NixOS: the archive named in /etc/nixos (configuration without flake) or the flake input.
fn nixos_mode(probe: &Probe, latest: Option<&str>) -> UpdateMode {
    let mut files: Vec<String> = Vec::new();
    for f in (probe.list)("/etc/nixos") {
        if f.ends_with(".nix") {
            files.push(f);
        } else {
            files.extend((probe.list)(&f).into_iter().filter(|g| g.ends_with(".nix")));
        }
    }
    files.sort();
    for f in &files {
        let Some(text) = (probe.read)(f) else { continue };
        let Some(i) = text.to_lowercase().find(ARCHIVE) else { continue };
        let rest = &text[i + ARCHIVE.len()..];
        let Some(r) = rest.split(".tar.gz").next().filter(|r| !r.is_empty() && r.len() < 60 && !r.contains(['"', '\n', ' ', '\''])) else {
            continue;
        };
        let rebuild = "sudo nixos-rebuild switch";
        let pinned = r.strip_prefix('v').is_some_and(valid_version);
        if !pinned {
            // a branch (main): the archive is fetched again once it is older than the cache delay
            return m("nixos", format!("{rebuild} --option tarball-ttl 0"), tr!("{f} suit la branche « {r} » : la reconstruction reprend la dernière version", "{f} follows the branch “{r}”: rebuilding takes the latest version"));
        }
        let Some(v) = latest else {
            return m("nixos", "", tr!("dans {f}, remplacez « {r} » par l'étiquette de la nouvelle version, puis {rebuild}", "in {f}, replace “{r}” with the tag of the new version, then {rebuild}"));
        };
        if r == format!("v{v}") {
            return m("nixos", rebuild, tr!("{f} désigne déjà la v{v} : il reste à reconstruire le système", "{f} already points to v{v}: the system only needs a rebuild"));
        }
        let (old, new) = (format!("archive/{r}.tar.gz"), format!("archive/v{v}.tar.gz"));
        let edit = format!("sudo sed -i -e 's|{old}|{new}|'");
        // a hash pinned next to the address (fetchTarball { url; sha256; }) must follow
        let window: String = rest.chars().take(300).collect();
        let hash = window.split("sha256").nth(1).and_then(|h| h.split('"').nth(1)).filter(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric() || "+/=-".contains(c)));
        let note = format!("{f} : {r} → v{v}");
        return match hash {
            Some(h) => m(
                "nixos",
                format!("h=$(nix-prefetch-url --unpack https://github.com/Kaguyu-M/orbiterm/{new}) && {edit} -e \"s|{h}|$h|\" {f} && {rebuild}"),
                tr!("{note} (et son empreinte sha256)", "{note} (and its sha256 hash)"),
            ),
            None => m("nixos", format!("{edit} {f} && {rebuild}"), note),
        };
    }
    if (probe.exists)("/etc/nixos/flake.nix") {
        let input = (probe.read)("/etc/nixos/flake.lock").is_some_and(|t| t.contains("\"orbiterm\""));
        let nix = nix_cmd(probe);
        let update = if input { format!("sudo {nix} flake update orbiterm") } else { format!("sudo {nix} flake update") };
        return m("nixos", format!("cd /etc/nixos && {update} && sudo nixos-rebuild switch"), "");
    }
    m(
        "nixos",
        "",
        tr!(
            "mettez à jour la source d'Orbiterm dans votre configuration NixOS (entrée du flake ou archive), puis sudo nixos-rebuild switch",
            "update the Orbiterm source in your NixOS configuration (flake input or archive), then sudo nixos-rebuild switch"
        ),
    )
}

/// "0.8.4": digits and dots only (the version goes into a download address).
pub fn valid_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    (2..=4).contains(&parts.len()) && parts.iter().all(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Numeric comparison: "0.10.0" is newer than "0.9.3".
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let p = |v: &str| v.split('.').map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (a, b) = (p(candidate), p(current));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

pub fn installer_name(version: &str) -> String {
    format!("Orbiterm_{version}_x64-setup.exe")
}

/// SHA-256 (lower-case hexadecimal) of `name` in a `sha256sum` listing.
pub fn expected_sum(listing: &str, name: &str) -> Option<String> {
    listing.lines().find_map(|l| {
        let (sum, file) = l.trim().split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        (file == name && sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then(|| sum.to_lowercase())
    })
}

pub fn release_url(version: &str, file: &str) -> String {
    format!("{DOWNLOAD}/v{version}/{file}")
}

/// Downloads the installer of `version` and checks it against the published SHA-256.
/// `progress(received, total)` is called as the bytes arrive. The file is deleted when the
/// check fails: nothing that was not verified stays on the disk.
#[cfg(windows)]
pub async fn download(version: &str, progress: impl Fn(u64, Option<u64>)) -> AppResult<std::path::PathBuf> {
    use sha2::{Digest, Sha256};
    use std::io::Write;

    const MAX: u64 = 400 * 1024 * 1024;
    if !valid_version(version) {
        return Err(AppError::Config(tr!("numéro de version invalide", "invalid version number")));
    }
    let net = |e: reqwest::Error| AppError::Conn(tr!("téléchargement impossible : {e}", "download failed: {e}"));
    let client = reqwest::Client::builder()
        .user_agent("orbiterm-updater")
        .https_only(true)
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(net)?;

    let name = installer_name(version);
    let sums = client.get(release_url(version, "SHA256SUMS.txt")).send().await.map_err(net)?;
    if sums.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(AppError::Config(tr!("la publication {version} est introuvable", "release {version} not found")));
    }
    let sums = sums.error_for_status().map_err(net)?.bytes().await.map_err(net)?;
    // the listing is trusted only when signed with the key of the application
    let unsigned = || AppError::Config(tr!("la liste des empreintes de la publication n'est pas signée par Orbiterm : installation annulée", "the hash list of the release is not signed by Orbiterm: installation cancelled"));
    let sig = client.get(release_url(version, "SHA256SUMS.txt.sig")).send().await.map_err(net)?;
    if sig.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(unsigned());
    }
    let sig = sig.error_for_status().map_err(net)?.text().await.map_err(net)?;
    if !signed_by(&sums, &sig, SIGNING_KEY) {
        return Err(unsigned());
    }
    let sums = String::from_utf8_lossy(&sums);
    let want = expected_sum(&sums, &name).ok_or_else(|| AppError::Config(tr!("empreinte de l'installateur absente de la publication", "installer hash missing from the release")))?;

    let mut resp = client.get(release_url(version, &name)).send().await.map_err(net)?.error_for_status().map_err(net)?;
    let total = resp.content_length();
    if total.is_some_and(|t| t > MAX) {
        return Err(AppError::Config("installateur anormalement volumineux".into()));
    }
    let dir = std::env::temp_dir().join("orbiterm-maj");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(&name);
    let mut file = std::fs::File::create(&path)?;
    let mut hash = Sha256::new();
    let mut got: u64 = 0;
    let res: AppResult<()> = async {
        while let Some(chunk) = resp.chunk().await.map_err(net)? {
            got += chunk.len() as u64;
            if got > MAX {
                return Err(AppError::Config("installateur anormalement volumineux".into()));
            }
            hash.update(&chunk);
            file.write_all(&chunk)?;
            progress(got, total);
        }
        file.flush()?;
        Ok(())
    }
    .await;
    drop(file);
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let res = res.and_then(|()| {
        if sum == want {
            Ok(())
        } else {
            Err(AppError::Config(tr!("l'empreinte SHA-256 du fichier téléchargé ne correspond pas à celle de la publication : installation annulée", "the SHA-256 hash of the downloaded file does not match the release's: installation cancelled")))
        }
    });
    if let Err(e) = res {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(path)
}

#[cfg(not(windows))]
pub async fn download(_version: &str, _progress: impl Fn(u64, Option<u64>)) -> AppResult<std::path::PathBuf> {
    Err(AppError::Config(tr!("la mise à jour intégrée n'existe que pour l'installateur Windows", "the built-in update only exists for the Windows installer")))
}

/// Switches of the installer for an update without any question: `/P` only shows a progress
/// bar, `/UPDATE` keeps the choices of the first installation, `/R` starts Orbiterm again.
pub const INSTALLER_ARGS: [&str; 3] = ["/P", "/R", "/UPDATE"];

/// Starts a verified installer. Windows asks for the authorisation itself when one is needed.
#[cfg(windows)]
pub fn launch(path: &std::path::Path) -> AppResult<()> {
    match std::process::Command::new(path).args(INSTALLER_ARGS).spawn() {
        Ok(_) => Ok(()),
        // 740: the program asks for elevation, which only the shell can grant
        Err(e) if e.raw_os_error() == Some(740) => {
            use std::os::windows::process::CommandExt;
            std::process::Command::new("cmd").args(["/C", "start", ""]).arg(path).args(INSTALLER_ARGS).creation_flags(0x0800_0000).spawn()?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

#[cfg(not(windows))]
pub fn launch(_path: &std::path::Path) -> AppResult<()> {
    Err(AppError::Config(tr!("la mise à jour intégrée n'existe que pour l'installateur Windows", "the built-in update only exists for the Windows installer")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(valid_version("0.8.4") && valid_version("1.0") && valid_version("10.20.30"));
        for bad in ["", "0.8.4/../x", "v0.8.4", "0.8.4-beta", "0..1", "1", "0.8.4 ", "0.8.x", "1.2.3.4.5"] {
            assert!(!valid_version(bad), "{bad}");
        }
        assert!(is_newer("0.8.4", "0.8.3") && is_newer("0.10.0", "0.9.9") && is_newer("1.0", "0.99.99"));
        assert!(!is_newer("0.8.3", "0.8.3") && !is_newer("0.8.2", "0.8.3") && !is_newer("0.8", "0.8.0"));
    }

    #[test]
    fn checksum_listing() {
        let a = "a".repeat(64);
        let b = "B".repeat(64);
        let text = format!("{a}  Orbiterm_0.8.4_amd64.deb\n{b} *Orbiterm_0.8.4_x64-setup.exe\nabc  court.exe\n");
        assert_eq!(expected_sum(&text, "Orbiterm_0.8.4_x64-setup.exe"), Some("b".repeat(64)));
        assert_eq!(expected_sum(&text, "Orbiterm_0.8.4_amd64.deb"), Some(a));
        assert_eq!(expected_sum(&text, "court.exe"), None); // not a SHA-256
        assert_eq!(expected_sum(&text, "setup.exe"), None); // the whole name must match
        assert_eq!(release_url("0.8.4", "SHA256SUMS.txt"), "https://github.com/Kaguyu-M/orbiterm/releases/download/v0.8.4/SHA256SUMS.txt");
    }

    #[test]
    fn checksum_signature() {
        // throwaway key made for this test only
        let key = "qSz7GGhLFLoj6Y1OEglAkQmlDvqu6r9+Tw9AXQt93BE=";
        let sig = "bEIJqQrtLn4hZuxNl7uL9vrd5kyJXwzqGRX8CEVMTLmT8dwp+BDoUmuHlG6PEiM1U+W6QD3yliL5V5JEghbFBA==";
        let data = b"aaaa  Orbiterm_9.9.9_x64-setup.exe\n";
        assert!(signed_by(data, sig, key));
        assert!(signed_by(data, &format!("{sig}\n"), key), "trailing newline of the .sig file");
        assert!(!signed_by(b"bbbb  Orbiterm_9.9.9_x64-setup.exe\n", sig, key), "other content");
        assert!(!signed_by(data, sig, SIGNING_KEY), "other key");
        assert!(!signed_by(data, "", key) && !signed_by(data, "pas du base64", key) && !signed_by(data, sig, "AAAA"));
        // the key built into the application is a valid Ed25519 public key
        use base64::Engine;
        let k = base64::engine::general_purpose::STANDARD.decode(SIGNING_KEY).expect("SIGNING_KEY en base64");
        assert!(ed25519_dalek::VerifyingKey::from_bytes(&k.try_into().expect("32 octets")).is_ok());
    }

    /// A fake computer: `files` = (path, content); folders are deduced from the paths.
    fn on(files: &[(&str, &str)], test: impl FnOnce(&Probe)) {
        let files: Vec<(String, String)> = files.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let exists = |p: &str| files.iter().any(|(f, _)| f == p || f.starts_with(&format!("{p}/")));
        let read = |p: &str| files.iter().find(|(f, _)| f == p).map(|(_, t)| t.clone());
        let list = |d: &str| {
            let mut out: Vec<String> = files
                .iter()
                .filter_map(|(f, _)| f.strip_prefix(&format!("{d}/")).map(|r| format!("{d}/{}", r.split('/').next().unwrap_or(""))))
                .collect();
            out.dedup();
            out
        };
        test(&Probe { exists: &exists, read: &read, list: &list, home: "/home/raph".into(), user: "raph".into() });
    }

    #[cfg(windows)]
    #[test]
    fn install_kind_windows() {
        let p = std::path::Path::new;
        on(&[], |probe| {
            assert_eq!(mode_of(p(r"C:\Users\x\scoop\apps\orbiterm\current\orbiterm.exe"), probe, None).kind, "scoop");
            assert_eq!(mode_of(p(r"C:\Outils\Orbiterm\orbiterm.exe"), probe, None).kind, "portable");
        });
        on(&[(r"C:\Users\x\AppData\Local\Orbiterm\uninstall.exe", "")], |probe| {
            let r = mode_of(p(r"C:\Users\x\AppData\Local\Orbiterm\orbiterm.exe"), probe, None);
            assert_eq!(r, m("installer", "", ""));
        });
    }

    #[cfg(not(windows))]
    #[test]
    fn install_kind_linux() {
        let p = std::path::Path::new;
        on(&[("/var/lib/dpkg/info/orbiterm.list", "")], |probe| assert_eq!(mode_of(p("/usr/bin/orbiterm"), probe, None).kind, "deb"));
        on(&[("/usr/bin/dnf", "")], |probe| assert_eq!(mode_of(p("/usr/bin/orbiterm"), probe, None).kind, "rpm"));
        on(&[("/var/lib/pacman/local/orbiterm-bin-1.0.9-1/desc", ""), ("/usr/bin/rpm", "")], |probe| {
            assert_eq!(mode_of(p("/usr/bin/orbiterm"), probe, None), m("pacman", "sudo pacman -Syu", ""))
        });
        on(&[], |probe| assert_eq!(mode_of(p("/home/x/orbiterm"), probe, None).kind, "other"));
        on(&[], |probe| assert_eq!(mode_of(p("/nix/store/abc-orbiterm-1.0.8/bin/.orbiterm-wrapped"), probe, None).kind, "nix-run"));
    }

    const SYS: (&str, &str) = ("/run/current-system/sw/bin/orbiterm", "");

    #[test]
    fn nixos_pinned_archive() {
        let conf = r#"{ config, pkgs, ... }:
let
  orbiterm = builtins.fetchTarball "https://github.com/Kaguyu-M/orbiterm/archive/v1.0.8.tar.gz";
in { imports = [ "${orbiterm}/nix/module.nix" ]; programs.orbiterm.enable = true; }"#;
        on(&[SYS, ("/etc/nixos/hardware-configuration.nix", "{ }"), ("/etc/nixos/configuration.nix", conf)], |probe| {
            let r = nix_mode(probe, Some("1.0.9"));
            assert_eq!(r.kind, "nixos");
            assert_eq!(
                r.hint,
                "sudo sed -i -e 's|archive/v1.0.8.tar.gz|archive/v1.0.9.tar.gz|' /etc/nixos/configuration.nix && sudo nixos-rebuild switch"
            );
            assert_eq!(r.note, "/etc/nixos/configuration.nix : v1.0.8 → v1.0.9");
            // already edited: only the rebuild is left
            assert_eq!(nix_mode(probe, Some("1.0.8")).hint, "sudo nixos-rebuild switch");
            assert_eq!(nix_mode(probe, None).hint, "");
        });
    }

    #[test]
    fn nixos_archive_with_hash_in_a_sub_folder() {
        let conf = r#"{ imports = [ "${builtins.fetchTarball {
    url = "https://github.com/Kaguyu-M/orbiterm/archive/v1.0.7.tar.gz";
    sha256 = "0abcdefghijklmnopqrs1234567890abcdefghijklmnopqrstu";
  }}/nix/module.nix" ]; }"#;
        on(&[SYS, ("/etc/nixos/configuration.nix", "{ imports = [ ./apps ]; }"), ("/etc/nixos/apps/orbiterm.nix", conf)], |probe| {
            let r = nix_mode(probe, Some("1.0.9"));
            assert_eq!(
                r.hint,
                "h=$(nix-prefetch-url --unpack https://github.com/Kaguyu-M/orbiterm/archive/v1.0.9.tar.gz) && sudo sed -i -e 's|archive/v1.0.7.tar.gz|archive/v1.0.9.tar.gz|' -e \"s|0abcdefghijklmnopqrs1234567890abcdefghijklmnopqrstu|$h|\" /etc/nixos/apps/orbiterm.nix && sudo nixos-rebuild switch"
            );
        });
    }

    #[test]
    fn nixos_branch_flake_profile_home_manager() {
        let main = r#"let o = builtins.fetchTarball "https://github.com/Kaguyu-M/orbiterm/archive/main.tar.gz"; in { }"#;
        on(&[SYS, ("/etc/nixos/configuration.nix", main)], |probe| {
            assert_eq!(nix_mode(probe, Some("1.0.9")).hint, "sudo nixos-rebuild switch --option tarball-ttl 0");
        });
        let lock = r#"{ "nodes": { "orbiterm": { "locked": {} } } }"#;
        on(&[SYS, ("/etc/nixos/configuration.nix", "{ }"), ("/etc/nixos/flake.nix", "{ }"), ("/etc/nixos/flake.lock", lock)], |probe| {
            assert_eq!(
                nix_mode(probe, Some("1.0.9")).hint,
                "cd /etc/nixos && sudo nix --extra-experimental-features 'nix-command flakes' flake update orbiterm && sudo nixos-rebuild switch"
            );
        });
        // flakes turned on in the Nix configuration: the plain command
        let conf = "build-users-group = nixbld\nexperimental-features = nix-command flakes\n";
        on(&[SYS, ("/etc/nixos/flake.nix", "{ }"), ("/etc/nixos/flake.lock", lock), ("/etc/nix/nix.conf", conf)], |probe| {
            assert_eq!(nix_mode(probe, Some("1.0.9")).hint, "cd /etc/nixos && sudo nix flake update orbiterm && sudo nixos-rebuild switch");
        });
        // Home Manager as a NixOS module: the system is rebuilt
        on(&[("/etc/profiles/per-user/raph/bin/orbiterm", ""), ("/etc/nixos/flake.nix", "{ }")], |probe| {
            assert_eq!(
                nix_mode(probe, None).hint,
                "cd /etc/nixos && sudo nix --extra-experimental-features 'nix-command flakes' flake update && sudo nixos-rebuild switch"
            );
        });
        on(&[("/home/raph/.nix-profile/manifest.json", r#"{"elements":{"orbiterm":{}}}"#), SYS], |probe| {
            assert_eq!(nix_mode(probe, None), m("nix-profile", "nix --extra-experimental-features 'nix-command flakes' profile upgrade orbiterm", ""));
        });
        let user_conf = ("/home/raph/.config/nix/nix.conf", "experimental-features = nix-command flakes");
        on(&[("/home/raph/.nix-profile/manifest.json", r#"{"elements":{"orbiterm":{}}}"#), user_conf], |probe| {
            assert_eq!(nix_mode(probe, None).hint, "nix profile upgrade orbiterm");
        });
        on(&[("/home/raph/.nix-profile/bin/orbiterm", "")], |probe| assert_eq!(nix_mode(probe, None).kind, "home-manager"));
    }
}
