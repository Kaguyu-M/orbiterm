//! Welcome box written in an SSH terminal before the server's own output: what the
//! session uses (direct or through a jump host, compression, SFTP browser, X11, agent).

/// Facts about the session known when it opens.
pub struct BannerInfo {
    pub user: String,
    pub host: String,
    pub port: u16,
    /// labels of the jump hosts crossed, in order ("user@gateway[:port]"); empty = direct
    pub jumps: Vec<String>,
    pub compression: bool,
    pub sftp_browser: bool,
    pub agent_forward: bool,
}

/// Outcome of the X11 forwarding request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum X11State {
    /// not asked for in the session settings
    Off,
    Accepted,
    /// the server refused it (X11Forwarding no, xauth missing…)
    Refused,
    /// the local display setting could not be used
    BadDisplay,
}

/// Inner width of the box (characters between the borders).
const WIDTH: usize = 70;

const FRAME: &str = "\x1b[33m";
const TITLE: &str = "\x1b[1;97m";
const SOFT: &str = "\x1b[37m";
const ARROW: &str = "\x1b[1;36m";
const YES: &str = "\x1b[1;32m✓\x1b[0m";
const NO: &str = "\x1b[1;31m✗\x1b[0m";
const RESET: &str = "\x1b[0m";

/// One line of the box: `text` holds colour codes, `plain` is the same text without them.
fn row(out: &mut String, text: &str, plain: &str) {
    let pad = WIDTH.saturating_sub(1 + plain.chars().count());
    out.push_str(&format!("{FRAME}│{RESET} {text}{}{FRAME}│{RESET}\r\n", " ".repeat(pad)));
}

fn centered(out: &mut String, colour: &str, plain: &str) {
    let len = plain.chars().count();
    let left = WIDTH.saturating_sub(len) / 2;
    let right = WIDTH.saturating_sub(len + left);
    out.push_str(&format!("{FRAME}│{RESET}{}{colour}{plain}{RESET}{}{FRAME}│{RESET}\r\n", " ".repeat(left), " ".repeat(right)));
}

/// Cuts `s` to `max` characters (with an ellipsis).
fn fit(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

fn item(out: &mut String, label: &str, on: bool, note: &str) {
    let mark = if on { YES } else { NO };
    let note = if note.is_empty() { String::new() } else { format!("  ({})", fit(note, 38)) };
    let plain = format!("  • {label:<18}:  ✓{note}");
    row(out, &format!("  • {label:<18}:  {mark}{SOFT}{note}{RESET}"), &plain);
}

/// The box, with CR LF line ends, ready to be written into the terminal.
pub fn render(info: &BannerInfo, x11: X11State) -> String {
    let mut out = String::from("\r\n");
    out.push_str(&format!("{FRAME}┌{}┐{RESET}\r\n", "─".repeat(WIDTH)));
    centered(&mut out, TITLE, &format!("• Orbiterm v{} •", env!("CARGO_PKG_VERSION")));
    centered(&mut out, SOFT, &tr!("(terminal, SSH, SFTP, bureau à distance et outils réseau)", "(terminal, SSH, SFTP, remote desktop and network tools)"));
    row(&mut out, "", "");
    let target = match (info.user.is_empty(), info.port) {
        (true, 22) => info.host.clone(),
        (true, p) => format!("{}:{p}", info.host),
        (false, 22) => format!("{}@{}", info.user, info.host),
        (false, p) => format!("{}@{}:{p}", info.user, info.host),
    };
    let target = fit(&target, WIDTH - 22);
    row(
        &mut out,
        &tr!("{ARROW}⮞{RESET} Session SSH vers {TITLE}{target}{RESET}", "{ARROW}⮞{RESET} SSH session to {TITLE}{target}{RESET}"),
        &tr!("⮞ Session SSH vers {target}", "⮞ SSH session to {target}"),
    );
    match info.jumps.as_slice() {
        [] => item(&mut out, &tr!("SSH direct", "Direct SSH"), true, ""),
        [j] => item(&mut out, &tr!("Rebond SSH", "SSH jump host"), true, &format!("via {j}")),
        hops => {
            // a chain: one line per hop, in the order they are crossed, never cut short
            item(&mut out, &tr!("Rebonds SSH", "SSH jump hosts"), true, &tr!("{} rebonds", "{} jump hosts", hops.len()));
            for (i, h) in hops.iter().enumerate() {
                let line = format!("      {}. {}", i + 1, fit(h, WIDTH - 12));
                row(&mut out, &format!("{SOFT}{line}{RESET}"), &line);
            }
        }
    }
    item(&mut out, &tr!("Compression SSH", "SSH compression"), info.compression, "");
    item(&mut out, &tr!("Navigateur SFTP", "SFTP browser"), info.sftp_browser, "");
    let (on, note) = match x11 {
        X11State::Off => (false, tr!("désactivée dans la session", "off in the session")),
        X11State::Accepted => (true, String::new()),
        X11State::Refused => (false, tr!("refusée par le serveur", "refused by the server")),
        X11State::BadDisplay => (false, tr!("affichage local invalide", "invalid local display")),
    };
    item(&mut out, &tr!("Redirection X11", "X11 forwarding"), on, &note);
    item(&mut out, &tr!("Transfert d'agent", "Agent forwarding"), info.agent_forward, "");
    row(&mut out, "", "");
    row(
        &mut out,
        &tr!("{ARROW}⮞{RESET} Aide et raccourcis clavier : menu {TITLE}Aide{RESET}.", "{ARROW}⮞{RESET} Help and keyboard shortcuts: {TITLE}Help{RESET} menu."),
        &tr!("⮞ Aide et raccourcis clavier : menu Aide.", "⮞ Help and keyboard shortcuts: Help menu."),
    );
    out.push_str(&format!("{FRAME}└{}┘{RESET}\r\n\r\n", "─".repeat(WIDTH)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(s: &str) -> String {
        let mut out = String::new();
        let mut esc = false;
        for c in s.chars() {
            if esc {
                if c.is_ascii_alphabetic() {
                    esc = false;
                }
            } else if c == '\x1b' {
                esc = true;
            } else {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn every_line_has_the_same_width() {
        let info = BannerInfo {
            user: "root".into(),
            host: "un-serveur-avec-un-nom-vraiment-tres-tres-long.exemple.interne.lan".into(),
            port: 2222,
            jumps: vec!["admin@passerelle-avec-un-nom-assez-long.exemple.org".into()],
            compression: true,
            sftp_browser: true,
            agent_forward: false,
        };
        for x11 in [X11State::Off, X11State::Accepted, X11State::Refused, X11State::BadDisplay] {
            let text = strip(&render(&info, x11));
            let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
            assert_eq!(lines.len(), 13);
            for l in &lines {
                assert_eq!(l.chars().count(), WIDTH + 2, "{l:?}");
            }
        }
    }

    #[test]
    fn shows_the_session_facts() {
        let info = BannerInfo {
            user: "root".into(),
            host: "192.168.0.205".into(),
            port: 22,
            jumps: vec![],
            compression: false,
            sftp_browser: true,
            agent_forward: false,
        };
        let text = strip(&render(&info, X11State::Refused));
        assert!(text.contains("⮞ Session SSH vers root@192.168.0.205 "));
        assert!(text.contains("• SSH direct        :  ✓"));
        assert!(text.contains("• Compression SSH   :  ✗"));
        assert!(text.contains("• Redirection X11   :  ✗  (refusée par le serveur)"));
        assert!(text.contains(&format!("Orbiterm v{}", env!("CARGO_PKG_VERSION"))));
    }

    #[test]
    fn a_chain_lists_every_hop() {
        let long = "operateur@bastion-de-secours-numero-deux.datacenter-paris.exemple.org:2222";
        let info = BannerInfo {
            user: "root".into(),
            host: "cible".into(),
            port: 22,
            jumps: vec!["admin@bastion:2222".into(), "interne".into(), long.into()],
            compression: false,
            sftp_browser: false,
            agent_forward: false,
        };
        let text = strip(&render(&info, X11State::Off));
        let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 13 + 3);
        for l in &lines {
            assert_eq!(l.chars().count(), WIDTH + 2, "{l:?}");
        }
        assert!(text.contains("• Rebonds SSH       :  ✓  (3 rebonds)"));
        let a = text.find("1. admin@bastion:2222").unwrap();
        let b = text.find("2. interne").unwrap();
        let c = text.find("3. operateur@bastion-de-secours").unwrap();
        assert!(a < b && b < c);
        // a single hop keeps the short form
        let one = BannerInfo { jumps: vec!["admin@bastion".into()], ..info };
        assert!(strip(&render(&one, X11State::Off)).contains("• Rebond SSH        :  ✓  (via admin@bastion)"));
    }
}
