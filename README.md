# Orbiterm

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="static/orbiterm-lockup-dark.svg">
  <img src="static/orbiterm-lockup-light.svg" alt="Orbiterm" width="300">
</picture>

**Français** · [English](README.en.md)

Terminal multi-protocoles multiplateforme (Windows + Linux) : onglets, sessions enregistrées, navigateur SFTP, tunnels SSH,
X11, RDP, VNC, FTP, navigateur web, écran partagé, MultiExec et macros. Application originale dont l'ergonomie s'inspire de MobaXterm.
Conception : [`docs/CONCEPTION.md`](docs/CONCEPTION.md).

**Dernière version :** voir les [Releases](https://github.com/Kaguyu-M/orbiterm/releases/latest) (le numéro s'affiche aussi dans Aide → À propos).

| Domaine | Fonctionnalités |
|---|---|
| Mise à jour | Recherche d'une nouvelle version au démarrage (désactivable) ou par le menu Aide ; sous Windows, la version installée **se met à jour depuis l'application** : téléchargement de l'installateur, vérification de son empreinte SHA-256, installation sans aucune question puis redémarrage. Scoop, zip portable, .deb, .rpm et Nix : la commande à lancer est indiquée |
| Sessions | SSH, Telnet, Rlogin, port série, Mosh, shells locaux (PowerShell, cmd, Git Bash…), WSL ; dossiers et sous-dossiers, rangement en **glissant les sessions ou les dossiers** (sélection multiple avec Ctrl / Maj + clic, ou clic droit → Déplacer vers…), **export / import de sessions dans un fichier** (une session, une sélection, un dossier ou tout ; clic droit dans la liste, sans les mots de passe), recherche, connexion rapide, sessions récentes ; quitter une session (exit, déconnexion du bureau distant) **ferme l'onglet et revient à l'accueil** (désactivable dans Paramètres → Général) ; une connexion qui ne répond pas échoue avec un message au lieu de charger indéfiniment |
| SSH | mot de passe (trousseau du système) ou clé (OpenSSH ou PuTTY `.ppk`), **clés de sécurité FIDO2** (`ed25519-sk`, `ecdsa-sk` : sous Windows, Windows demande de toucher la clé ; sous Linux, par l’agent SSH du système), **certificats OpenSSH** (`<clé>-cert.pub` trouvé à côté de la clé, ou choisi dans la session, ou `CertificateFile` de `~/.ssh/config` ; aussi dans les agents et pour les rebonds ; un certificat expiré est signalé), **vérification en deux étapes** (code d'une application d'authentification, PIN, Duo… demandé dans une fenêtre ; le mot de passe mémorisé répond seul à la question « Password » ; aussi après une clé ou l'agent quand le serveur exige une seconde méthode), **agent SSH** (agent Orbiterm qui garde les clés déverrouillées, agent OpenSSH / Pageant du système, transfert d’agent en option), vérification des clés d'hôte, navigateur SFTP, compression, commande distante, keepalive ; **encadré d'accueil** en haut du terminal (connexion directe ou par rebond, compression, SFTP, X11 accepté ou refusé par le serveur, transfert d'agent ; désactivable dans Paramètres → SSH), bandeau au-dessus du terminal (copier, coller, effacer, session SFTP, plein écran, fermer la session), barre d’informations du serveur sous le terminal (CPU, mémoire, disque, réseau, durée de fonctionnement, utilisateurs) ; depuis un onglet SSH : **session SFTP séparée** enregistrée (même serveur, même compte, mot de passe mémorisé dans le trousseau) |
| Bureaux distants | RDP **intégré dans l'onglet** (image transmise en **H.264** par le pipeline graphique, comme le client Bureau à distance de Windows : 10 à 30 fois moins de données qu'avant ; décodage par Windows, et sous Linux par GStreamer : carte graphique (VA-API) ou processeur (gst-libav, openh264), affichage par la **carte graphique** (WebGL, désactivable dans Paramètres → Affichage), réglage **Qualité de l'image** par session : automatique, réseau local ou **lien lent / VPN** plus réactif (l'automatique ne le choisit qu'au-delà de 40 ms de réponse, et laisse le serveur mesurer le lien pendant la session pour adapter l'image), **échelle d'affichage** transmise au serveur (125 %, 150 % : le bureau distant est dessiné à la bonne taille, suit le passage de la fenêtre sur un autre écran), **reconnexion automatique** après une mise en veille ou une coupure Wi-Fi (bandeau « Connexion perdue » avec bouton Annuler ; option par session, aussi disponible pour SSH), **transport UDP** comme le client de Windows (repli automatique sur TCP ; option « Transport » par session), **cache d'images persistant** (premier affichage et reconnexion plus rapides), connexion au **bureau à distance d'Ubuntu** (GNOME Remote Desktop, « connexion à distance » : écran de connexion d'Ubuntu puis bureau de l'utilisateur), client IronRDP : NLA, certificat vérifié comme les clés SSH, mot de passe dans le trousseau, bureau adapté à la taille de l'onglet, **plein écran comme le Bureau à distance de Windows** (barre de connexion escamotable en haut : épingler, statistiques, réduire, quitter le plein écran, se déconnecter ; **déplaçable comme dans mstsc** (le long du bord, ou sur un autre écran pour y passer le plein écran ; double-clic pour quitter le plein écran) ; la touche Windows / Super, Alt+Tab, Alt+Échap, Ctrl+Échap, Alt+F4 vont à l'ordinateur distant ; sous Windows, Ctrl+Alt+Fin envoie Ctrl+Alt+Suppr et Ctrl+Alt+Pause passe en plein écran ou en sort ; option « Raccourcis » : sous Windows par défaut **dès que le bureau distant a le clavier, même en fenêtre** (comme RustDesk : le menu Démarrer s'ouvre sur l'ordinateur distant, pas sur celui-ci ; signalé « raccourcis → distant » dans la barre de l'onglet), sinon en plein écran seulement, ou jamais), **multi-écran** (tous les écrans du poste), **passerelle RD** (RD Gateway), Ctrl+Alt+Suppr, **presse-papiers partagé** (texte, dans les deux sens, aussi avec Windows en transport UDP), **son de l’ordinateur distant** lu dans l’onglet (option « Son » ; Windows en TCP comme en UDP, bureau à distance d'Ubuntu, xrdp), **partage d’un dossier local** (lecteur redirigé : « Ce PC » sous Windows, ~/thinclient_drives avec xrdp), coller du texte, bouton **Fermer la session** (fermeture de la session Windows ou Linux, ou simple déconnexion), barre d’informations du poste distant ; option fenêtre séparée mstsc / FreeRDP), VNC intégré dans l'onglet (noVNC : mot de passe mémorisable, ajustement, lecture seule, Ctrl+Alt+Suppr, presse-papiers) |
| Fichiers | onglets SFTP et FTP / FTPS autonomes à **deux volets** : l'explorateur du poste local (emplacements et disques, nouveau dossier, renommer, corbeille, masquable et redimensionnable) à côté des fichiers distants, transferts en **glissant d'un volet à l'autre** ou avec les boutons Envoyer / Télécharger, **sélection multiple** (Ctrl + clic, Maj + clic, Ctrl + A) pour envoyer, télécharger ou supprimer plusieurs éléments à la fois, **progression des transferts** (pourcentage, vitesse, temps restant) (explorateur plein onglet avec colonnes, envoi / téléchargement / glisser-déposer de fichiers **et de dossiers entiers**, menu contextuel, droits d’accès (chmod), nouveau fichier, copie du chemin, ouverture avec le programme par défaut du poste), édition des fichiers distants (double-clic, renvoyés au serveur à l’enregistrement), navigateur SFTP qui suit le dossier du terminal (serveurs Linux), repli automatique sur SCP et les commandes du shell quand le serveur ne propose pas SFTP (dropbear, équipements réseau) |
| Éditeur | onglet éditeur de texte (coloration syntaxique, rechercher / remplacer, aller à la ligne, encodage et fins de ligne conservés), fichiers locaux (Ctrl+Maj+O) ou distants |
| Comparaison | onglet de comparaison de deux fichiers (côte à côte, recopie d'un bloc d'un côté à l'autre, enregistrement) ou de deux dossiers (fichiers identiques, différents, absents d'un côté ; double-clic pour comparer un fichier) |
| Navigateur | onglet web intégré (précédent / suivant / actualiser / barre d'adresse), sans aucun accès aux commandes d'Orbiterm |
| Réseau | redirections -L / -R / -D (SOCKS) par session, gestionnaire de tunnels (démarrage auto), rebond SSH (jump host, aussi pour RDP / VNC), **rebonds enchaînés** comme `ProxyJump` (`admin@bastion:2222,interne`, un mot de passe par rebond), redirection X11 (VcXsrv / Xming / X natif ; sous Windows, **installation de VcXsrv en un clic** depuis Paramètres → Serveur X, via winget) |
| Outils | **générateur de clés SSH** (Ed25519, ECDSA, RSA ; enregistrement OpenSSH ou PuTTY `.ppk`, phrase secrète ; conversion d’une clé existante entre les deux formats), export / import de toute la configuration (sessions, dossiers, macros, tunnels, préférences ; jamais de mot de passe), recherche des mises à jour (menu Aide), scanner de ports (plages, sous-réseaux /24, listes prédéfinies, ouverture directe d'une session SSH / RDP / VNC / web sur un port trouvé), ports ouverts et connexions du poste (avec le programme), Wake-on-LAN (machines mémorisées) |
| Serveurs intégrés | HTTP (liste des dossiers, reprise de téléchargement), TFTP (blksize / tsize, PXE), FTP (compte ou anonyme), SSH/SFTP (mot de passe et/ou clés publiques autorisées, shell du poste, commandes, SFTP limité au dossier partagé), Telnet (shell du poste, non chiffré), Iperf (mesure de débit avec un client `iperf3`, TCP, normal / inverse / plusieurs flux), **VNC** (partage de l'écran de ce poste avec n'importe quelle visionneuse VNC : affichage seul par défaut ou prise de contrôle clavier / souris, mot de passe obligatoire ; Windows, et Linux sous X11) ; lecture seule possible, écoute locale ou réseau, journal d'activité en direct, démarrage avec Orbiterm |
| Terminal | transferts ZMODEM (`rz` sur le serveur : envoyer des fichiers, `sz` : recevoir ; Ctrl+C interrompt), écran partagé (2 côte à côte, 2 superposés, grille 2×2, mosaïque), MultiExec (saisie dans plusieurs terminaux), macros (enregistrer / rejouer, macro lancée au démarrage d’une session), recherche (Ctrl+Maj+F), mots-clés en couleur (erreurs, avertissements, succès, états `running` / `stopped`…, adresses IPv4 / IPv6 / MAC, dates, liens, invite du shell quand le serveur ne la colore pas), journalisation des sessions dans des fichiers texte (Documents/Orbiterm/journaux par défaut), commentaire de session (info-bulle), thèmes, zoom, **résumé du système à l’ouverture d’un shell** façon fastfetch (logo de la distribution, version, noyau, processeur, mémoire, disque, adresse IP ; SSH vers Linux, BSD, macOS, terminaux locaux et WSL ; rien à installer sur le serveur) |
| Import | MobaXterm (`MobaXterm.ini`, exports `.moba`), PuTTY, OpenSSH `~/.ssh/config` — sans jamais importer de mot de passe ; les hôtes de **`~/.ssh/config` sont aussi affichés en direct** dans l’arbre (lus comme OpenSSH : `Include`, `Host *`, `ProxyJump` par alias ; mis à jour quand le fichier change) |
| Apparence | interface épurée, **mode clair / sombre** (ou suivre le système, menu Affichage → Mode sombre), **thèmes d'interface** au choix (Affichage → Thème, ou Paramètres → Affichage) : crème, brun, **Cyberpunk néon**, **Gris sombre** et **Gris clair** (esthétique classique), chacun aussi en **style moderne** (Affichage → Style moderne : rail d'icônes à la place de la barre d'outils, formes arrondies, icônes au trait, plus une palette **violette**), **les terminaux suivent le thème de l’interface** (sauf thème choisi dans la session ou dans Paramètres → Style) ; palette brun profond / noisette / olive / ambre / crème, thèmes de terminal « Orbiterm brun » et « Orbiterm crème » ; **style des terminaux** (Paramètres → Style) : éditeur de thèmes de couleurs (fond, texte, curseur, sélection, 16 couleurs ANSI, import d’un schéma Windows Terminal), **16 polices intégrées**, rien à installer, toutes avec les icônes Nerd Fonts des invites Starship, Powerlevel10k, Oh My Posh (Cascadia Mono / Code, JetBrains Mono, Fira Code / Mono, Hack, Source Code Pro, Ubuntu Mono, DejaVu Sans Mono, Liberation Mono, Noto Sans Mono, IBM Plex Mono, Roboto Mono, Inconsolata, Iosevka, MesloLGS NF ; plus Consolas, Lucida Console, Courier New du système sous Windows), interligne, espace entre les lettres, graisse, **image de fond** avec voile réglable, aperçu en direct |
| Configuration | fenêtre Paramètres : général, terminal, SSH, serveur X, affichage ; **interface en français ou en anglais** (Affichage → Langue, langue du système par défaut) ; **raccourcis clavier modifiables** (Aide → Raccourcis clavier : plusieurs raccourcis par action, repris par les menus et les terminaux) |

Disponible pour **Windows** (installateur, version portable, Scoop) et **Linux** : Debian / Ubuntu (dépôt APT), Fedora (dépôt DNF), Arch Linux / Omarchy (dépôt pacman) et NixOS / Nix. Paquets winget et AUR : bientôt.

Comparaison détaillée avec MobaXterm : [`docs/COMPARAISON_MOBAXTERM.md`](docs/COMPARAISON_MOBAXTERM.md).

---

## Tester l'application (recette)

### 1. Installer

| Système | Commande |
|---|---|
| **Windows** (winget) | *bientôt* : `winget install Kaguyu-M.Orbiterm` (paquet en cours de validation par Microsoft) |
| **Windows** (Scoop) | `scoop bucket add orbiterm https://github.com/Kaguyu-M/orbiterm` puis `scoop install orbiterm/orbiterm` |
| **Debian / Ubuntu** | voir ci-dessous (dépôt APT signé) |
| **Fedora** | voir ci-dessous (dépôt DNF signé) |
| **Arch Linux / Omarchy** | voir ci-dessous (dépôt pacman signé) ; AUR `orbiterm-bin` *bientôt* |
| **NixOS / Nix** | `nix profile install github:Kaguyu-M/orbiterm` |

Les fichiers (installateur Windows, version portable, .deb, .rpm) sont aussi sur la page
[Releases](https://github.com/Kaguyu-M/orbiterm/releases/latest). Page d’installation : https://kaguyu-m.github.io/orbiterm/

**Debian / Ubuntu** (Debian 13, Ubuntu 24.04 ou plus récent) :
```bash
sudo curl -fsSLo /usr/share/keyrings/orbiterm.asc https://kaguyu-m.github.io/orbiterm/orbiterm.asc
sudo curl -fsSLo /etc/apt/sources.list.d/orbiterm.sources https://kaguyu-m.github.io/orbiterm/orbiterm.sources
sudo apt update && sudo apt install orbiterm
```

**Fedora** (41 ou plus récent) :
```bash
sudo curl -fsSLo /etc/yum.repos.d/orbiterm.repo https://kaguyu-m.github.io/orbiterm/orbiterm.repo
sudo dnf install orbiterm
```

**Arch Linux / Omarchy** (dépôt pacman signé ; `gst-libav` pour le RDP en H.264) :
```bash
curl -fsSL https://kaguyu-m.github.io/orbiterm/orbiterm.asc | sudo pacman-key --add -
sudo pacman-key --lsign-key C855DF19C2A7518B
printf '\n[orbiterm]\nServer = https://kaguyu-m.github.io/orbiterm/arch/$arch\n' | sudo tee -a /etc/pacman.conf
sudo pacman -Sy orbiterm-bin gst-libav
```
Depuis l’AUR (`yay -S orbiterm-bin`) : *bientôt*.

**NixOS**, installation permanente dans le `flake.nix` du système :
```nix
inputs.orbiterm.url = "github:Kaguyu-M/orbiterm";
# puis dans la configuration :
imports = [ inputs.orbiterm.nixosModules.default ];
programs.orbiterm.enable = true;
```
(ou `environment.systemPackages = [ inputs.orbiterm.packages.x86_64-linux.default ];`, ou Home Manager : `home.packages`).
Essai sans installer : `nix run github:Kaguyu-M/orbiterm`.
Si Nix répond « experimental Nix feature 'nix-command' is disabled » (réglage par défaut de NixOS), ajouter
`--extra-experimental-features 'nix-command flakes'` juste après `nix`, ou activer ces fonctions une fois pour toutes
dans la configuration NixOS : `nix.settings.experimental-features = [ "nix-command" "flakes" ];`.

**NixOS sans flake**, directement dans `/etc/nixos/configuration.nix` :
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
puis `sudo nixos-rebuild switch`. Orbiterm est compilé sur la machine (une vingtaine de minutes la première fois) ;
chaque `nixos-rebuild switch` reprend ensuite la dernière version publiée (l'archive est revérifiée au bout d'une heure).

Mises à jour : `scoop update`, `apt upgrade`, `dnf upgrade`, `pacman -Syu`, `nix profile upgrade` ; NixOS avec flake : `sudo nix flake update orbiterm` puis `sudo nixos-rebuild switch` ; NixOS sans flake : remplacer l'étiquette de l'archive (`v1.0.8` → `v1.0.9`) dans la configuration, ou avec `main.tar.gz` : `sudo nixos-rebuild switch --option tarball-ttl 0`. Quand une version sort, Orbiterm détecte comment il a été installé et affiche la commande exacte à copier (Aide → Rechercher les mises à jour).

> L'installateur Windows n'est pas signé : Windows SmartScreen peut afficher « Windows a protégé votre ordinateur ».
> Clique sur **Informations complémentaires → Exécuter quand même**.

> Sous Linux, les mots de passe mémorisés vont dans le trousseau du bureau (GNOME Keyring, KWallet, KeePassXC…
> via Secret Service). S'il est verrouillé, le système demande de le déverrouiller ; sans réponse, Orbiterm
> continue et redemande simplement le mot de passe.

> **Paramètres → Gestion des mots de passe…** liste les mots de passe qu'Orbiterm garde dans le trousseau
> (sessions, passerelles, VNC, serveurs intégrés) et permet de les remplacer ou de les supprimer ; leur valeur
> n'est jamais affichée.

### 2. Serveur de test (aucun serveur Linux nécessaire)
`livrables\serveur-de-test.exe` démarre un serveur SSH/SFTP sur `127.0.0.1:2222` (utilisateur `test`, mot de passe `test`)
avec un mini-shell (`help`, `echo`, `whoami`, `size`, `colors`, `xtest`, `exit`). Il accepte aussi les redirections de
ports et X11. Sa clé change à chaque démarrage : l'alerte « La clé du serveur a CHANGÉ » est alors normale.

- `livrables\serveur-ftp-de-test.exe` : FTP sur `127.0.0.1:2121` (`test` / `test` ou anonyme), dossier `%TEMP%\orbiterm-ftp-test`.
- `livrables\serveur-rdp-de-test.exe` : RDP sur `127.0.0.1:3390` (`test` / `test`, NLA) ; mire de couleurs, la touche `A` (position physique) peint le bas en jaune, un clic dessine un carré blanc, une tonalité de 440 Hz est jouée à la connexion. Option `--gateway 8444` : passerelle RD de test (HTTPS auto-signé, `gw` / `gwpass`).
- `livrables\serveur-vnc-de-test.exe` : VNC sur `127.0.0.1:5901` (mot de passe `test`) ; mire de couleurs, la touche `a` peint le bas en jaune, `b` en cyan, un carré blanc suit la souris.

### Liste de contrôle

| # | Vérification |
|---|---|
| 1 | **Session** → SSH 127.0.0.1:2222, utilisateur `test` → mot de passe, empreinte, terminal + onglet **Sftp** à gauche |
| 2 | Connexion rapide (en haut de la barre latérale) : `test@127.0.0.1:2222`, `powershell`, `cmd`, `wsl` |
| 3 | **Sessions → Importer des sessions…** : tes sessions MobaXterm apparaissent dans « Import MobaXterm » avec la même arborescence |
| 4 | **Split** : 2 côte à côte / grille 2×2 ; cliquer un onglet l'affiche dans le cadre sélectionné |
| 5 | **MultiExec** : taper une commande l'envoie à tous les terminaux ; décocher « saisie » exclut un terminal |
| 6 | Barre latérale **Macros** : Enregistrer → taper des commandes → Arrêter → nommer ; ▶ rejoue la macro |
| 7 | **Tunnels** : créer un tunnel local, le démarrer (LED verte), l'arrêter ; « Paramètres réseau » d'une session : rebond et redirections |
| 8 | **Paramètres** : curseur, copie à la sélection, keepalive SSH, démarrage auto du serveur X… |
| 9 | **Session → FTP** 127.0.0.1:2121 (`test`) puis **SFTP** 127.0.0.1:2222 : explorateur en plein onglet |
| 10 | **Session → VNC** 127.0.0.1:5901 → mot de passe `test` (cocher « Mémoriser ») → mire ; touche `a` = bas jaune |
| 11 | **Session → RDP** 127.0.0.1:3390 (`test` / `test`) puis une machine Windows de ton réseau : le bureau s'affiche **dans l'onglet** ; clavier, souris, molette, redimensionnement de la fenêtre, **Plein écran** (survoler le haut de l'écran pour faire apparaître la barre de connexion, ou Ctrl+Alt+Pause pour le quitter) |
| 12 | **Session → Navigateur** : une URL (ex. `https://example.com`) ; ouvrir un menu masque la page le temps du menu |
| 13 | **Serveurs** : HTTP sur un dossier, Démarrer → ouvrir l'adresse affichée dans un navigateur ; journal mis à jour. FTP en anonyme, SSH avec un mot de passe (`ssh utilisateur@127.0.0.1`). Windows peut demander d'autoriser Orbiterm dans le pare-feu si « ce poste uniquement » est décoché |
| 14 | **Outils → Scanner de ports** sur ton réseau (`192.168.x.0/24`, « communs ») ; bouton SSH / RDP / Web sur un port trouvé. **Ports ouverts** : filtre par programme. **Wake-on-LAN** : adresse MAC d'une machine |
| 15 | Fermer / rouvrir : sessions, tunnels, macros, serveurs et réglages conservés |

Les données sont dans `%APPDATA%\Orbiterm\Orbiterm\config\` (`sessions.toml`, `known_hosts`) ;
les mots de passe dans le **Gestionnaire d'identifiants Windows** (entrées `…orbiterm`).

---

## Développement

Prérequis : Rust (stable), Node.js 20+, sous Windows les Build Tools C++ de Visual Studio,
sous Linux (Debian) `build-essential pkg-config libwebkit2gtk-4.1-dev libssl-dev libdbus-1-dev libxdo-dev libayatana-appindicator3-dev librsvg2-dev` (voir https://tauri.app/start/prerequisites/).

```bash
npm install
npm run tauri dev            # lancer en mode développement
cd src-tauri && cargo test   # tests unitaires + bout en bout (SSH, SFTP, FTP, VNC, RDP, tunnels, rebond, X11, PTY, Telnet, import, serveurs intégrés, scanner)
npm run check                # vérification TypeScript/Svelte
npm test                     # tests de l'interface (Vitest)
npm run tauri build          # installateurs : .exe (NSIS) sous Windows, .deb + .rpm sous Linux
nix build path:.             # paquet Nix (NixOS), résultat dans ./result
cargo run --example test_server -- 2222   # serveur SSH/SFTP de test (user test / test)
cargo run --example ftp_test_server        # FTP de test sur 2121
cargo run --example vnc_test_server        # VNC de test sur 5901 (mot de passe test)
cargo run --example builtin_server -- iperf 5201   # un serveur intégré seul (http, tftp, ftp, ssh, telnet, iperf ; mot de passe : ORB_SERVER_PW)
cd tools/rdp-test-server && cargo run       # RDP de test sur 3390 (test / test) — utilisé par tests/rdp.rs
```

### Structure

```
src/                         interface (Svelte 5 + xterm.js)
  routes/+page.svelte        fenêtre principale : menus, barre d'outils, onglets, écran partagé, À propos
  lib/app.svelte.ts          état global (onglets, split, MultiExec, macros)
  lib/prefs.ts               préférences de l'interface, dispositions de l'écran partagé
  lib/themes.ts              liste des thèmes : une palette dans une forme (classique ou moderne)
  lib/theme.css              thèmes de l'interface et styles communs
  lib/modern-base.css        style moderne, partie commune avec Orbimail ; lib/modern.css : les vues d'Orbiterm
  lib/icons-line.ts          icônes au trait du style moderne
  lib/Prompts.svelte         questions et messages : clé d'hôte, double authentification, confirmation, erreur
  lib/Terminal.svelte        terminal xterm.js relié à une connexion
  lib/Sidebar.svelte         sessions / outils / macros / SFTP
  lib/SessionDialog.svelte   paramètres d'une session
  lib/TunnelManager.svelte   gestionnaire de tunnels
  lib/SettingsDialog.svelte  configuration générale
  lib/ImportDialog.svelte    import MobaXterm / PuTTY / OpenSSH
  lib/EditorView.svelte      onglet éditeur de texte (CodeMirror)
  lib/DiffView.svelte        onglet de comparaison de fichiers / dossiers
  lib/update.ts              recherche des mises à jour (publications GitHub)
  lib/zmodem.ts              transferts ZMODEM dans le terminal (zmodem.js)
  lib/highlight.ts           mots-clés en couleur, suivi des lignes du terminal
  lib/VncView.svelte         visionneuse VNC (noVNC)
  lib/RdpView.svelte         bureau RDP dans l'onglet (canvas, clavier par scancodes)
  lib/gfxgpu.ts, h264.ts     pipeline graphique RDP composé par la carte graphique (WebCodecs + WebGL)
  lib/shortcuts.ts           raccourcis clavier modifiables
  lib/transfer.ts            progression des transferts
  lib/ExternalView.svelte    onglet d'une session RDP ouverte dans une fenêtre séparée (mstsc)
  lib/ServersDialog.svelte   fenêtre des serveurs intégrés
  lib/PortScanner.svelte, OpenPorts.svelte, WakeOnLan.svelte  outils réseau
  lib/BrowserView.svelte     onglet navigateur (webview native enfant)
src-tauri/src/               backend Rust
  ssh/, forward.rs, x11.rs   SSH (russh : handler, auth), redirections, X11
  pty.rs, telnet.rs, serial.rs  terminaux locaux, Telnet/Rlogin, port série
  sftp.rs, known_hosts.rs    SFTP, clés d'hôte
  scp.rs                     navigateur de fichiers sans SFTP (commandes du shell + SCP)
  editor.rs                  fichiers texte de l’éditeur (encodage, fins de ligne)
  dircmp.rs, bundle.rs       comparaison de dossiers, export / import de la configuration
  termlog.rs                 journaux des sessions (fichiers texte)
  config.rs, secrets.rs      sessions.toml (écriture atomique), trousseau du système
  importer.rs                import de sessions
  rdp_client/                client RDP intégré (IronRDP) + pont WebSocket vers l'onglet : certs, connection, active
  rdp_channels.rs            canaux RDP : presse-papiers (cliprdr) et dossier partagé (rdpdr)
  rdp_udp.rs, rdp_cache.rs   transport UDP du RDP, cache d'images persistant
  rdp_gpu.rs, gst_h264.rs    commandes du pipeline graphique pour l'onglet, décodage H.264 par GStreamer (Linux)
  rdstls.rs                  RDSTLS et redirection (bureau à distance d'Ubuntu)
  keyhook.rs                 capture des raccourcis du bureau distant (Windows)
  banner.rs                  encadré d'accueil des terminaux SSH
  updater.rs                 mise à jour depuis l'application (installateur vérifié par SHA-256)
  ftp.rs, rdp.rs, vnc.rs     FTP/FTPS (suppaftp), RDP externe (mstsc / FreeRDP), pont WebSocket ↔ VNC
  browser.rs                 webviews enfants du navigateur
  servers/                   serveurs intégrés HTTP, TFTP, FTP (libunftp), SSH (russh), Telnet, Iperf, VNC (vncd.rs + screen.rs : capture et saisie GDI / X11) ; sftp_server.rs
  nettools.rs                scanner de ports, sockets du poste, Wake-on-LAN
  commands/, tools_commands.rs     API exposée à l'interface
src-tauri/examples/                 serveurs de test SSH/SFTP, FTP, VNC ; lancement d'un serveur intégré seul
src-tauri/vendor/                   crates IronRDP modifiées (repères « Orbiterm patch »)
tools/rdp-test-server/              serveur RDP de test (projet Cargo séparé)
src-tauri/tests/                    tests de bout en bout
```

## Signature et intégrité des fichiers

- Toutes les versions sont compilées sur les serveurs de GitHub (workflow [`release.yml`](.github/workflows/release.yml)), uniquement à partir du code de ce dépôt.
- Windows : le programme et l'installateur **ne sont pas encore signés** (Authenticode) ; au premier lancement, Windows SmartScreen peut afficher « éditeur inconnu ». La publication sait déjà les signer dès qu'un certificat sera disponible (voir [packaging/signpath](packaging/signpath/README.md)).
- La liste des empreintes de chaque publication (`SHA256SUMS.txt`) est signée (Ed25519) et vérifiée par la mise à jour intégrée, qui refuse un fichier modifié.
- Les dépôts APT / DNF / pacman sont signés avec la clé GPG du projet.
- Auteur et relecteur : [Kaguyu-M](https://github.com/Kaguyu-M) — toute contribution extérieure (pull request) est relue avant d'être intégrée.

## Confidentialité (privacy policy)

Orbiterm ne collecte aucune donnée : pas de télémétrie, pas de statistiques, pas de compte.

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

Seules connexions faites sans action explicite : au démarrage, la recherche d'une nouvelle version interroge `api.github.com` (page publique des versions de ce dépôt) ; elle se désactive dans Paramètres. Toutes les autres connexions (SSH, RDP, VNC, FTP…, téléchargement d'une mise à jour, installation de VcXsrv) sont lancées par l'utilisateur. Les mots de passe restent dans le trousseau du système et ne sont jamais envoyés ailleurs qu'au serveur auquel ils sont destinés.

## Licence

MIT — voir [LICENSE](LICENSE). Les bibliothèques utilisées gardent leur propre licence (par exemple zmodem.js : Apache-2.0, xterm.js et CodeMirror : MIT).
