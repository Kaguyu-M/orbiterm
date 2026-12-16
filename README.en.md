# Orbiterm

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="static/orbiterm-lockup-dark.svg">
  <img src="static/orbiterm-lockup-light.svg" alt="Orbiterm" width="300">
</picture>

[Français](README.md) · **English**

Cross-platform multi-protocol terminal (Windows + Linux): tabs, saved sessions, SFTP browser, SSH tunnels,
X11, RDP, VNC, FTP, web browser, split screen, MultiExec and macros. An original application whose ergonomics are inspired by MobaXterm.
Design notes (in French): [`docs/CONCEPTION.md`](docs/CONCEPTION.md).

**Latest version:** see the [Releases](https://github.com/Kaguyu-M/orbiterm/releases/latest) (the number is also shown in Help → About).

The interface is available in **English and French** (Settings → View → Language; follows the system language by default).

| Area | Features |
|---|---|
| Updates | Checks for a new version at start-up (can be turned off) or from the Help menu; on Windows, the installed version **updates itself from the application**: download of the installer, check of its SHA-256 hash, silent installation, then restart. Scoop, portable zip, .deb, .rpm and Nix: the command to run is shown |
| Sessions | SSH, Telnet, Rlogin, serial port, Mosh, local shells (PowerShell, cmd, Git Bash…), WSL; folders and sub-folders, organised by **dragging sessions or folders** (multiple selection with Ctrl / Shift + click, or right-click → Move to…), **export / import of sessions to a file** (one session, a selection, a folder or everything; right-click in the list, without passwords), search, quick connect, recent sessions; leaving a session (exit, remote desktop logoff) **closes the tab and returns to the home screen** (can be turned off in Settings → General); a connection that does not answer fails with a message instead of loading forever |
| SSH | password (system keyring) or key (OpenSSH or PuTTY `.ppk`), **FIDO2 security keys** (`ed25519-sk`, `ecdsa-sk`: on Windows, Windows asks you to touch the key; on Linux, through the system SSH agent), **OpenSSH certificates** (`<key>-cert.pub` found next to the key, or chosen in the session, or `CertificateFile` from `~/.ssh/config`; also in agents and for jump hosts; an expired certificate is reported), **two-step verification** (code from an authenticator app, PIN, Duo… asked in a dialog; the saved password answers the "Password" prompt by itself; also after a key or the agent when the server requires a second method), **SSH agent** (Orbiterm agent that keeps keys unlocked, system OpenSSH agent / Pageant, optional agent forwarding), host key checking, SFTP browser, compression, remote command, keepalive; **welcome box** at the top of the terminal (direct or jump connection, compression, SFTP, X11 accepted or refused by the server, agent forwarding; can be turned off in Settings → SSH), strip above the terminal (copy, paste, clear, SFTP session, full screen, close the session), server information bar below the terminal (CPU, memory, disk, network, uptime, users); from an SSH tab: **separate SFTP session** saved (same server, same account, password kept in the keyring) |
| Remote desktops | RDP **embedded in the tab** (picture sent as **H.264** through the graphics pipeline, like the Windows Remote Desktop client: 10 to 30 times less data than before; decoded by Windows, and on Linux by GStreamer: graphics card (VA-API) or processor (gst-libav, openh264)), drawing by the **graphics card** (WebGL, can be turned off in Settings → View), per-session **Picture quality** setting: automatic, local network or **slow link / VPN**, more responsive (automatic only picks it beyond 40 ms of response time, and lets the server measure the link during the session to adapt the picture), **display scale** sent to the server (125 %, 150 %: the remote desktop is drawn at the right size, follows the window to another screen), **automatic reconnection** after sleep or a Wi-Fi cut ("Connection lost" banner with a Cancel button; per-session option, also available for SSH), **UDP transport** like the Windows client (automatic fallback to TCP; per-session "Transport" option), **persistent bitmap cache** (faster first display and reconnection), connection to **Ubuntu's remote desktop** (GNOME Remote Desktop, "remote login": Ubuntu login screen then the user's desktop), IronRDP client: NLA, certificate checked like SSH keys, password in the keyring, desktop sized to the tab, **full screen like Windows Remote Desktop** (sliding connection bar at the top: pin, statistics, minimise, leave full screen, disconnect; **movable as in mstsc** (along the edge, or onto another screen to take the full screen there; double-click to leave full screen); the Windows / Super key, Alt+Tab, Alt+Esc, Ctrl+Esc, Alt+F4 go to the remote computer; on Windows, Ctrl+Alt+End sends Ctrl+Alt+Del and Ctrl+Alt+Pause enters or leaves full screen; "Shortcuts" option: on Windows by default **as soon as the remote desktop has the keyboard, even in a window** (like RustDesk: the Start menu opens on the remote computer, not on this one; shown as "shortcuts → remote" in the tab bar), otherwise in full screen only, or never), **multi-monitor** (every screen of the computer), **RD Gateway**, Ctrl+Alt+Del, **shared clipboard** (text, both ways, also with Windows over UDP), **sound from the remote computer** played in the tab ("Sound" option; Windows over TCP and UDP, Ubuntu remote desktop, xrdp), **sharing of a local folder** (redirected drive: "This PC" on Windows, ~/thinclient_drives with xrdp), text paste, **Close the session** button (logs off the Windows or Linux session, or simply disconnects), remote computer information bar; option of a separate mstsc / FreeRDP window), VNC embedded in the tab (noVNC: password can be saved, scaling, view only, Ctrl+Alt+Del, clipboard) |
| Files | standalone SFTP and FTP / FTPS tabs with **two panes**: the local file explorer (places and drives, new folder, rename, recycle bin, can be hidden and resized) next to the remote files, transfers by **dragging from one pane to the other** or with the Upload / Download buttons, **multiple selection** (Ctrl + click, Shift + click, Ctrl + A) to upload, download or delete several items at once, **transfer progress** (percentage, speed, time left) (full-tab explorer with columns, upload / download / drag and drop of files **and whole folders**, context menu, permissions (chmod), new file, copy of the path, opening with the computer's default program), editing of remote files (double-click, sent back to the server on save), SFTP browser that follows the terminal's folder (Linux servers), automatic fallback to SCP and shell commands when the server does not offer SFTP (dropbear, network equipment) |
| Editor | text editor tab (syntax highlighting, find / replace, go to line, encoding and line endings kept), local files (Ctrl+Shift+O) or remote ones |
| Compare | tab comparing two files (side by side, copy of a block from one side to the other, saving) or two folders (identical, different, missing on one side; double-click to compare a file) |
| Browser | embedded web tab (back / forward / reload / address bar), without any access to Orbiterm's commands |
| Network | -L / -R / -D (SOCKS) forwards per session, tunnel manager (auto start), SSH jump host (also for RDP / VNC), **chained jumps** like `ProxyJump` (`admin@bastion:2222,internal`, one password per jump), X11 forwarding (VcXsrv / Xming / native X; on Windows, **one-click VcXsrv installation** from Settings → X server, through winget) |
| Tools | **SSH key generator** (Ed25519, ECDSA, RSA; saved as OpenSSH or PuTTY `.ppk`, passphrase; conversion of an existing key between both formats), export / import of the whole configuration (sessions, folders, macros, tunnels, preferences; never any password), update check (Help menu), port scanner (ranges, /24 subnets, predefined lists, direct opening of an SSH / RDP / VNC / web session on a port found), open ports and connections of the computer (with the program), Wake-on-LAN (saved machines) |
| Built-in servers | HTTP (folder listing, download resume), TFTP (blksize / tsize, PXE), FTP (account or anonymous), SSH/SFTP (password and/or authorised public keys, computer's shell, commands, SFTP limited to the shared folder), Telnet (computer's shell, unencrypted), Iperf (throughput test with an `iperf3` client, TCP, normal / reverse / several streams), **VNC** (sharing of this computer's screen with any VNC viewer: view only by default or keyboard / mouse control, password required; Windows, and Linux under X11); read only possible, local or network listening, live activity log, start with Orbiterm |
| Terminal | ZMODEM transfers (`rz` on the server: send files, `sz`: receive; Ctrl+C interrupts), split screen (2 side by side, 2 stacked, 2×2 grid, tiles), MultiExec (typing in several terminals), macros (record / replay, macro run when a session starts), search (Ctrl+Shift+F), coloured keywords (errors, warnings, successes, `running` / `stopped` states…, IPv4 / IPv6 / MAC addresses, dates, links, shell prompt when the server does not colour it), session logging to text files (Documents/Orbiterm/journaux by default), session comment (tooltip), themes, zoom, **system summary when a shell opens**, fastfetch style (distribution logo, version, kernel, processor, memory, disk, IP address; SSH to Linux, BSD, macOS, local terminals and WSL; nothing to install on the server) |
| Import | MobaXterm (`MobaXterm.ini`, `.moba` exports), PuTTY, OpenSSH `~/.ssh/config` — never importing any password; the hosts of **`~/.ssh/config` are also shown live** in the tree (read like OpenSSH: `Include`, `Host *`, `ProxyJump` by alias; updated when the file changes) |
| Appearance | clean interface, **light / dark mode** (or follow the system, View → Dark mode), **interface themes** to choose from (View → Theme, or Settings → View): cream, brown, **Cyberpunk neon**, **Dark grey** and **Light grey** (classic look), each also in the **modern style** (View → Modern style: an icon rail instead of the toolbar, rounded shapes, line icons, plus a **violet** palette), **the terminals follow the interface theme** (unless a theme is chosen in the session or in Settings → Style); deep brown / hazel / olive / amber / cream palette, "Orbiterm brown" and "Orbiterm cream" terminal themes; **terminal style** (Settings → Style): colour theme editor (background, text, cursor, selection, 16 ANSI colours, import of a Windows Terminal scheme), **16 built-in fonts**, nothing to install, all with the Nerd Fonts icons of Starship, Powerlevel10k, Oh My Posh prompts (Cascadia Mono / Code, JetBrains Mono, Fira Code / Mono, Hack, Source Code Pro, Ubuntu Mono, DejaVu Sans Mono, Liberation Mono, Noto Sans Mono, IBM Plex Mono, Roboto Mono, Inconsolata, Iosevka, MesloLGS NF; plus Consolas, Lucida Console, Courier New from the system on Windows), line height, letter spacing, weight, **background picture** with an adjustable veil, live preview |
| Settings | Settings dialog: general, terminal, SSH, X server, display; **interface in English or French** (View → Language, system language by default); **customisable keyboard shortcuts** (Help → Keyboard shortcuts: several shortcuts per action, used by the menus and the terminals) |

Available for **Windows** (installer, portable version, Scoop) and **Linux**: Debian / Ubuntu (APT repository), Fedora (DNF repository), Arch Linux / Omarchy (pacman repository) and NixOS / Nix. winget and AUR packages: coming soon.

Detailed comparison with MobaXterm (in French): [`docs/COMPARAISON_MOBAXTERM.md`](docs/COMPARAISON_MOBAXTERM.md).

---

## Trying the application

### 1. Install

| System | Command |
|---|---|
| **Windows** (winget) | *coming soon*: `winget install Kaguyu-M.Orbiterm` (package being validated by Microsoft) |
| **Windows** (Scoop) | `scoop bucket add orbiterm https://github.com/Kaguyu-M/orbiterm` then `scoop install orbiterm/orbiterm` |
| **Debian / Ubuntu** | see below (signed APT repository) |
| **Fedora** | see below (signed DNF repository) |
| **Arch Linux / Omarchy** | see below (signed pacman repository); AUR `orbiterm-bin` *coming soon* |
| **NixOS / Nix** | `nix profile install github:Kaguyu-M/orbiterm` |

The files (Windows installer, portable version, .deb, .rpm) are also on the
[Releases](https://github.com/Kaguyu-M/orbiterm/releases/latest) page. Installation page: https://kaguyu-m.github.io/orbiterm/en.html

**Debian / Ubuntu** (Debian 13, Ubuntu 24.04 or newer):
```bash
sudo curl -fsSLo /usr/share/keyrings/orbiterm.asc https://kaguyu-m.github.io/orbiterm/orbiterm.asc
sudo curl -fsSLo /etc/apt/sources.list.d/orbiterm.sources https://kaguyu-m.github.io/orbiterm/orbiterm.sources
sudo apt update && sudo apt install orbiterm
```

**Fedora** (41 or newer):
```bash
sudo curl -fsSLo /etc/yum.repos.d/orbiterm.repo https://kaguyu-m.github.io/orbiterm/orbiterm.repo
sudo dnf install orbiterm
```

**Arch Linux / Omarchy** (signed pacman repository; `gst-libav` for RDP in H.264):
```bash
curl -fsSL https://kaguyu-m.github.io/orbiterm/orbiterm.asc | sudo pacman-key --add -
sudo pacman-key --lsign-key C855DF19C2A7518B
printf '\n[orbiterm]\nServer = https://kaguyu-m.github.io/orbiterm/arch/$arch\n' | sudo tee -a /etc/pacman.conf
sudo pacman -Sy orbiterm-bin gst-libav
```
From the AUR (`yay -S orbiterm-bin`): *coming soon*.

**NixOS**, permanent installation in the system's `flake.nix`:
```nix
inputs.orbiterm.url = "github:Kaguyu-M/orbiterm";
# then in the configuration:
imports = [ inputs.orbiterm.nixosModules.default ];
programs.orbiterm.enable = true;
```
(or `environment.systemPackages = [ inputs.orbiterm.packages.x86_64-linux.default ];`, or Home Manager: `home.packages`).
Try without installing: `nix run github:Kaguyu-M/orbiterm`.
If Nix answers "experimental Nix feature 'nix-command' is disabled" (NixOS default), add
`--extra-experimental-features 'nix-command flakes'` right after `nix`, or turn these features on once and for all
in the NixOS configuration: `nix.settings.experimental-features = [ "nix-command" "flakes" ];`.

**NixOS without flakes**, directly in `/etc/nixos/configuration.nix`:
```nix
{ config, pkgs, ... }:
let
  orbiterm = builtins.fetchTarball "https://github.com/Kaguyu-M/orbiterm/archive/main.tar.gz";
in
{
  imports = [ "${orbiterm}/nix/module.nix" ];
  programs.orbiterm.enable = true;
}
```
then `sudo nixos-rebuild switch`. Orbiterm is compiled on the machine (about twenty minutes the first time);
each `nixos-rebuild switch` then takes the latest published version (the archive is checked again after one hour).

Updates: `scoop update`, `apt upgrade`, `dnf upgrade`, `pacman -Syu`, `nix profile upgrade`; NixOS with flakes: `sudo nix flake update orbiterm` then `sudo nixos-rebuild switch`; NixOS without flakes: replace the archive's tag (`v1.0.8` → `v1.0.9`) in the configuration, or with `main.tar.gz`: `sudo nixos-rebuild switch --option tarball-ttl 0`. When a version comes out, Orbiterm detects how it was installed and shows the exact command to copy (Help → Check for updates).

> The Windows installer is not signed: Windows SmartScreen may show "Windows protected your PC".
> Click **More info → Run anyway**.

> On Linux, saved passwords go to the desktop keyring (GNOME Keyring, KWallet, KeePassXC…
> through Secret Service). If it is locked, the system asks to unlock it; without an answer, Orbiterm
> carries on and simply asks for the password again.

> **Settings → Password management…** lists the passwords Orbiterm keeps in the keyring
> (sessions, gateways, VNC, built-in servers) and lets you replace or delete them; their value
> is never shown.

### 2. Test servers (no Linux server needed)
`livrables\serveur-de-test.exe` starts an SSH/SFTP server on `127.0.0.1:2222` (user `test`, password `test`)
with a mini shell (`help`, `echo`, `whoami`, `size`, `colors`, `xtest`, `exit`). It also accepts port
and X11 forwarding. Its key changes at each start: the "The server key has CHANGED" warning is then expected.

- `livrables\serveur-ftp-de-test.exe`: FTP on `127.0.0.1:2121` (`test` / `test` or anonymous), folder `%TEMP%\orbiterm-ftp-test`.
- `livrables\serveur-rdp-de-test.exe`: RDP on `127.0.0.1:3390` (`test` / `test`, NLA); colour pattern, the `A` key (physical position) paints the bottom yellow, a click draws a white square, a 440 Hz tone plays on connection. Option `--gateway 8444`: test RD gateway (self-signed HTTPS, `gw` / `gwpass`).
- `livrables\serveur-vnc-de-test.exe`: VNC on `127.0.0.1:5901` (password `test`); colour pattern, the `a` key paints the bottom yellow, `b` cyan, a white square follows the mouse.

### Checklist

| # | Check |
|---|---|
| 1 | **Session** → SSH 127.0.0.1:2222, user `test` → password, fingerprint, terminal + **Sftp** tab on the left |
| 2 | Quick connect (top of the sidebar): `test@127.0.0.1:2222`, `powershell`, `cmd`, `wsl` |
| 3 | **Sessions → Import sessions…**: your MobaXterm sessions appear under "MobaXterm import" with the same tree |
| 4 | **Split**: 2 side by side / 2×2 grid; clicking a tab shows it in the selected frame |
| 5 | **MultiExec**: typing a command sends it to every terminal; unticking "input" leaves a terminal out |
| 6 | **Macros** sidebar: Record → type commands → Stop → name it; ▶ replays the macro |
| 7 | **Tunnels**: create a local tunnel, start it (green LED), stop it; a session's "Network settings": jump host and forwards |
| 8 | **Settings**: cursor, copy on select, SSH keepalive, X server auto start… |
| 9 | **Session → FTP** 127.0.0.1:2121 (`test`) then **SFTP** 127.0.0.1:2222: full-tab explorer |
| 10 | **Session → VNC** 127.0.0.1:5901 → password `test` (tick "Remember") → pattern; `a` key = yellow bottom |
| 11 | **Session → RDP** 127.0.0.1:3390 (`test` / `test`) then a Windows machine on your network: the desktop shows **in the tab**; keyboard, mouse, wheel, window resizing, **Full screen** (hover the top of the screen to reveal the connection bar, or Ctrl+Alt+Pause to leave it) |
| 12 | **Session → Browser**: a URL (e.g. `https://example.com`); opening a menu hides the page while the menu is open |
| 13 | **Servers**: HTTP on a folder, Start → open the address shown in a browser; log updated. FTP as anonymous, SSH with a password (`ssh user@127.0.0.1`). Windows may ask to allow Orbiterm through the firewall if "this computer only" is unticked |
| 14 | **Tools → Port scanner** on your network (`192.168.x.0/24`, "common"); SSH / RDP / Web button on a port found. **Open ports**: filter by program. **Wake-on-LAN**: MAC address of a machine |
| 15 | Close / reopen: sessions, tunnels, macros, servers and settings kept |

Data is in `%APPDATA%\Orbiterm\Orbiterm\config\` (`sessions.toml`, `known_hosts`);
passwords in the **Windows Credential Manager** (`…orbiterm` entries).

---

## Development

Requirements: Rust (stable), Node.js 20+, on Windows the Visual Studio C++ Build Tools,
on Linux (Debian) `build-essential pkg-config libwebkit2gtk-4.1-dev libssl-dev libdbus-1-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev` (see https://tauri.app/start/prerequisites/).

```bash
npm install
npm run tauri dev            # run in development mode
cd src-tauri && cargo test   # unit + end-to-end tests (SSH, SFTP, FTP, VNC, RDP, tunnels, jump host, X11, PTY, Telnet, import, built-in servers, scanner)
npm run check                # TypeScript/Svelte check
npm run i18n                 # every interface text has its English translation
npm test                     # interface unit tests (Vitest)
npm run tauri build          # installers: .exe (NSIS) on Windows, .deb + .rpm on Linux
nix build path:.             # Nix package (NixOS), result in ./result
cargo run --example test_server -- 2222   # test SSH/SFTP server (user test / test)
cargo run --example ftp_test_server        # test FTP on 2121
cargo run --example vnc_test_server        # test VNC on 5901 (password test)
cargo run --example builtin_server -- iperf 5201   # one built-in server alone (http, tftp, ftp, ssh, telnet, iperf; password: ORB_SERVER_PW)
cd tools/rdp-test-server && cargo run       # test RDP on 3390 (test / test) — used by tests/rdp.rs
```

The code and its comments are in English; the interface texts are written in French and translated in
`src/lib/i18n-en.ts` (backend messages: `tr!("français", "English")` in Rust).

### Layout

```
src/                         interface (Svelte 5 + xterm.js)
  routes/+page.svelte        main window: menus, toolbar, tabs, split screen, About
  lib/app.svelte.ts          global state (tabs, split, MultiExec, macros)
  lib/prefs.ts               interface preferences, split-screen layouts
  lib/themes.ts              list of themes: a palette in a form (classic or modern)
  lib/theme.css              interface themes and shared styles
  lib/modern-base.css        modern style, part shared with Orbimail; lib/modern.css: Orbiterm's views
  lib/icons-line.ts          line icons of the modern style
  lib/Prompts.svelte         questions and messages: host key, two-factor, confirmation, error
  lib/i18n.svelte.ts, i18n-en.ts  interface language, English translations
  lib/Terminal.svelte        xterm.js terminal bound to a connection
  lib/Sidebar.svelte         sessions / tools / macros / SFTP
  lib/SessionDialog.svelte   settings of a session
  lib/TunnelManager.svelte   tunnel manager
  lib/SettingsDialog.svelte  general settings
  lib/ImportDialog.svelte    MobaXterm / PuTTY / OpenSSH import
  lib/EditorView.svelte      text editor tab (CodeMirror)
  lib/DiffView.svelte        file / folder comparison tab
  lib/update.ts              update check (GitHub releases)
  lib/zmodem.ts              ZMODEM transfers in the terminal (zmodem.js)
  lib/highlight.ts           coloured keywords, tracking of terminal lines
  lib/VncView.svelte         VNC viewer (noVNC)
  lib/RdpView.svelte         RDP desktop in the tab (canvas, keyboard by scancodes)
  lib/gfxgpu.ts, h264.ts     RDP graphics pipeline composed by the graphics card (WebCodecs + WebGL)
  lib/shortcuts.ts           customisable keyboard shortcuts
  lib/transfer.ts            transfer progress
  lib/ExternalView.svelte    tab of an RDP session opened in a separate window (mstsc)
  lib/ServersDialog.svelte   built-in servers dialog
  lib/PortScanner.svelte, OpenPorts.svelte, WakeOnLan.svelte  network tools
  lib/BrowserView.svelte     browser tab (native child webview)
src-tauri/src/               Rust backend
  i18n.rs                    language of backend messages (tr! macro)
  ssh/, forward.rs, x11.rs   SSH (russh: handler, auth), forwards, X11
  pty.rs, telnet.rs, serial.rs  local terminals, Telnet/Rlogin, serial port
  sftp.rs, known_hosts.rs    SFTP, host keys
  scp.rs                     file browser without SFTP (shell commands + SCP)
  editor.rs                  editor text files (encoding, line endings)
  dircmp.rs, bundle.rs       folder comparison, configuration export / import
  termlog.rs                 session logs (text files)
  config.rs, secrets.rs      sessions.toml (atomic write), system keyring
  importer.rs                session import
  rdp_client/                embedded RDP client (IronRDP) + WebSocket bridge to the tab: certs, connection, active
  rdp_channels.rs            RDP channels: clipboard (cliprdr) and shared folder (rdpdr)
  rdp_udp.rs, rdp_cache.rs   RDP UDP transport, persistent bitmap cache
  rdp_gpu.rs, gst_h264.rs    graphics pipeline commands for the tab, H.264 decoding by GStreamer (Linux)
  rdstls.rs                  RDSTLS and redirection (Ubuntu remote desktop)
  keyhook.rs                 capture of remote desktop shortcuts (Windows)
  banner.rs                  welcome box of SSH terminals
  updater.rs                 update from the application (installer checked by SHA-256)
  ftp.rs, rdp.rs, vnc.rs     FTP/FTPS (suppaftp), external RDP (mstsc / FreeRDP), WebSocket ↔ VNC bridge
  browser.rs                 browser child webviews
  servers/                   built-in HTTP, TFTP, FTP (libunftp), SSH (russh), Telnet, Iperf, VNC servers (vncd.rs + screen.rs: GDI / X11 capture and input); sftp_server.rs
  nettools.rs                port scanner, computer sockets, Wake-on-LAN
  commands/, tools_commands.rs     API exposed to the interface
src-tauri/examples/                 test SSH/SFTP, FTP, VNC servers; one built-in server alone
src-tauri/vendor/                   modified IronRDP crates ("Orbiterm patch" markers)
tools/rdp-test-server/              test RDP server (separate Cargo project)
src-tauri/tests/                    end-to-end tests
```

## File signing and integrity

- Every version is compiled on GitHub's servers (workflow [`release.yml`](.github/workflows/release.yml)), only from the code of this repository.
- Windows: the program and the installer **are not signed yet** (Authenticode); on first start, Windows SmartScreen may show "unknown publisher". The release can already sign them as soon as a certificate is available (see [packaging/signpath](packaging/signpath/README.md)).
- The hash list of each release (`SHA256SUMS.txt`) is signed (Ed25519) and checked by the built-in update, which refuses a modified file.
- The APT / DNF / pacman repositories are signed with the project's GPG key.
- Author and reviewer: [Kaguyu-M](https://github.com/Kaguyu-M) — every outside contribution (pull request) is reviewed before being merged.

## Privacy policy

Orbiterm collects no data: no telemetry, no statistics, no account.

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

The only connection made without an explicit action: at start-up, the check for a new version queries `api.github.com` (public page of this repository's releases); it can be turned off in Settings. Every other connection (SSH, RDP, VNC, FTP…, download of an update, VcXsrv installation) is started by the user. Passwords stay in the system keyring and are never sent anywhere but to the server they are meant for.

## Licence

MIT — see [LICENSE](LICENSE). The libraries used keep their own licence (for instance zmodem.js: Apache-2.0, xterm.js and CodeMirror: MIT).
