<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { theme } from "$lib/theme.svelte";
  import { i18n, resolveLang, tr, tk } from "$lib/i18n.svelte";
  import { api, describe, forwardLabel, IS_WINDOWS, protocol, viewOf, type AuthPrompt, type HostKeyPrompt, type ServerKind } from "$lib/api";
  import { actionOf, menuLabel, type ActionId } from "$lib/shortcuts";
  import ShortcutsDialog from "$lib/ShortcutsDialog.svelte";
  import BrowserView from "$lib/BrowserView.svelte";
  import EditorView from "$lib/EditorView.svelte";
  import DiffView from "$lib/DiffView.svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { checkUpdate, type UpdateInfo } from "$lib/update";
  import UpdateDialog from "$lib/UpdateDialog.svelte";
  import ExternalView from "$lib/ExternalView.svelte";
  import FilesView from "$lib/FilesView.svelte";
  import VncView from "$lib/VncView.svelte";
  import RdpView from "$lib/RdpView.svelte";
  import RemoteInfo from "$lib/RemoteInfo.svelte";
  import TermBar from "$lib/TermBar.svelte";
  import { app, HOME, type Tab } from "$lib/app.svelte";
  import { SPLIT_LABELS, type SplitMode } from "$lib/prefs";
  import { UI_THEMES, otherForm, otherTone, terminalOf, themeOf, type UiTheme } from "$lib/themes";
  import ImportDialog from "$lib/ImportDialog.svelte";
  import PasswordsDialog from "$lib/PasswordsDialog.svelte";
  import SettingsDialog from "$lib/SettingsDialog.svelte";
  import { startBus, onConnectionClosed } from "$lib/bus";
  import ContextMenu from "$lib/ContextMenu.svelte";
  import HomeTab from "$lib/HomeTab.svelte";
  import Icon from "$lib/Icon.svelte";
  import Logo from "$lib/Logo.svelte";
  import MenuBar, { type Menu, type MenuItem } from "$lib/MenuBar.svelte";
  import Modal from "$lib/Modal.svelte";
  import Prompts from "$lib/Prompts.svelte";
  import SessionDialog from "$lib/SessionDialog.svelte";
  import Sidebar from "$lib/Sidebar.svelte";
  import Terminal, { terminals } from "$lib/Terminal.svelte";
  import Toolbar, { type ToolButton } from "$lib/Toolbar.svelte";
  import TunnelManager from "$lib/TunnelManager.svelte";
  import ServersDialog from "$lib/ServersDialog.svelte";
  import PortScanner from "$lib/PortScanner.svelte";
  import OpenPorts from "$lib/OpenPorts.svelte";
  import WakeOnLan from "$lib/WakeOnLan.svelte";
  import KeyGenerator from "$lib/KeyGenerator.svelte";

  import pkg from "../../package.json";
  // after the components: the global styles keep coming after theirs, as when they were in <style>
  import "$lib/theme.css";
  import "$lib/modern-base.css";
  import "$lib/modern.css";
  const VERSION = pkg.version;
  let upd: { state: "idle" | "checking" | "done" | "error"; info?: UpdateInfo; msg?: string } = $state({ state: "idle" });
  /** version compared with the publications (tests may pretend to run an older one) */
  const current = () => (window as unknown as { __orbitermVersion?: string }).__orbitermVersion ?? VERSION;
  /** new version offered in the update dialog */
  let offer = $state<UpdateInfo | null>(null);
  async function runUpdateCheck() {
    about = true;
    upd = { state: "checking" };
    try {
      upd = { state: "done", info: await checkUpdate(current()) };
      if (upd.info?.newer) {
        about = false;
        offer = upd.info;
      }
    } catch (e) {
      upd = { state: "error", msg: e instanceof Error ? e.message : String(e) };
    }
  }
  /** At start-up: silent, and only speaks when a version the user has not skipped exists. */
  async function startupUpdateCheck() {
    if (!app.prefs.updateCheck) return;
    try {
      const info = await checkUpdate(current());
      upd = { state: "done", info };
      if (info.newer && info.latest !== app.prefs.updateSkip && !offer) offer = info;
    } catch {
      // no network: nothing to say
    }
  }
  let about = $state(false);
  let shortcuts = $state(false);

  const term = () => (app.active ? terminals.get(app.active.key) : undefined);

  async function toggleFullscreen() {
    // a remote desktop goes to its own full screen (connection bar, Windows key and Alt+Tab
    // sent to the remote computer, as with the Windows Remote Desktop client)
    if (app.active?.session.kind === "rdp" && app.active.state === "open") {
      window.dispatchEvent(new Event("orbiterm-rdp-full"));
      return;
    }
    const w = getCurrentWindow();
    await w.setFullscreen(!(await w.isFullscreen()));
  }
  function toggleDark() {
    setUiTheme(otherTone(app.prefs.uiTheme, theme.dark));
  }
  // switching the form and back returns to the same theme, violet included
  let before: UiTheme | null = null;
  function switchForm() {
    const cur = app.prefs.uiTheme;
    const to = before && otherForm(before) === cur ? before : otherForm(cur);
    before = cur;
    setUiTheme(to);
  }
  /** modern form: the menus open from the icon rail */
  let menuShown = $state(false);
  function setUiTheme(id: UiTheme) {
    app.prefs.uiTheme = id;
    app.savePrefs();
  }
  function togglePref(k: "sidebar" | "toolbar" | "menubar" | "statusbar") {
    app.prefs[k] = !app.prefs[k];
    app.savePrefs();
  }

  function sessionItems(): MenuItem[] {
    const list = [...app.store.sessions].sort((a, b) => a.name.localeCompare(b.name));
    if (!list.length) return [{ label: tr("(aucune session enregistrée)"), disabled: true }];
    return list.slice(0, 40).map((s) => ({ label: s.name, icon: protocol(s.kind).icon, action: () => app.openSession(s) }));
  }

  function splitItems(): MenuItem[] {
    return (Object.keys(SPLIT_LABELS) as SplitMode[]).map((m) => ({
      label: SPLIT_LABELS[m],
      icon: m === "single" ? "terminal" : "split",
      checked: app.split === m,
      action: () => app.setSplit(m),
    }));
  }

  function macroItems(): MenuItem[] {
    const list: MenuItem[] = app.store.macros.map((m) => ({
      label: tr("Rejouer : {name}", { name: m.name }),
      icon: "play",
      disabled: app.playing,
      action: () => app.playMacro(m),
    }));
    return [
      app.recording
        ? { label: tr("Arrêter l'enregistrement"), icon: "stop", action: () => app.stopRecording() }
        : { label: tr("Enregistrer une macro"), icon: "record", disabled: !app.active, action: () => app.startRecording() },
      { label: tr("Gérer les macros"), icon: "macro", action: () => openSide("macros") },
      ...(list.length ? [{ sep: true } as MenuItem, ...list] : []),
    ];
  }

  function openSide(t: "sessions" | "tools" | "macros") {
    app.sideTab = t;
    app.prefs.sidebar = true;
  }

  function viewItems(): MenuItem[] {
    return [
      ...splitItems(),
      { sep: true },
      { label: tr("Barre latérale"), checked: app.prefs.sidebar, shortcut: sc("sidebar"), action: () => togglePref("sidebar") },
      { label: tr("Barre d'outils"), checked: app.prefs.toolbar && !theme.modern, disabled: theme.modern, action: () => togglePref("toolbar") },
      { label: tr("Barre de menus"), checked: theme.modern ? menuShown : app.prefs.menubar, action: () => (theme.modern ? (menuShown = !menuShown) : togglePref("menubar")) },
      { label: tr("Barre d'état"), checked: app.prefs.statusbar, action: () => togglePref("statusbar") },
      { sep: true },
      { label: tr("Mode sombre"), checked: theme.dark, action: toggleDark },
      { label: tr("Style moderne"), checked: theme.modern, action: switchForm },
      ...UI_THEMES.filter((t) => t.modern === theme.modern).map((t) => ({ label: tr("Thème : {name}", { name: t.label }), checked: themeOf(app.prefs.uiTheme).id === t.id, action: () => setUiTheme(t.id) })),
      { sep: true as const },
      { label: tr("Plein écran"), icon: "view", shortcut: sc("fullscreen"), action: toggleFullscreen },
      { sep: true },
      { label: tr("Agrandir le texte"), shortcut: sc("zoomIn"), disabled: !app.active, action: () => term()?.zoom(1) },
      { label: tr("Réduire le texte"), shortcut: sc("zoomOut"), disabled: !app.active, action: () => term()?.zoom(-1) },
      { label: tr("Taille normale"), shortcut: sc("zoomReset"), disabled: !app.active, action: () => term()?.zoom(0) },
    ];
  }

  const menus: Menu[] = $derived([
    {
      label: tr("Terminal"),
      items: () => [
        { label: tr("Ouvrir un nouveau terminal local"), icon: "terminal", shortcut: sc("newTerminal"), action: () => app.startLocalTerminal() },
        ...app.shells.slice(1).map((sh) => ({
          label: tr("Nouveau terminal : {name}", { name: sh.label }),
          icon: sh.id.startsWith("wsl:") ? "wsl" : "shell",
          action: () => app.startLocalTerminal(sh.id),
        })),
        { sep: true },
        { label: tr("Copier"), icon: "copy", shortcut: sc("copy"), disabled: !app.active, action: () => term()?.copy() },
        { label: tr("Coller"), shortcut: sc("paste"), disabled: !app.active, action: () => term()?.paste() },
        { label: tr("Tout sélectionner"), disabled: !app.active, action: () => term()?.selectAll() },
        { label: tr("Rechercher…"), icon: "search", shortcut: sc("search"), disabled: !app.active, action: () => term()?.search() },
        { label: tr("Effacer l'historique"), disabled: !app.active, action: () => term()?.clear() },
        { sep: true },
        { label: tr("MultiExec (saisie dans tous les terminaux)"), icon: "multiexec", checked: app.multiExec, disabled: !app.tabs.length, action: () => app.toggleMultiExec() },
        { sep: true },
        { label: tr("Renommer l'onglet"), icon: "edit", disabled: !app.active, action: () => app.active && app.renameTab(app.active) },
        { label: tr("Dupliquer l'onglet"), icon: "copy", disabled: !app.active, action: () => app.active && app.duplicateTab(app.active) },
        { label: tr("Reconnecter"), icon: "refresh", disabled: !app.active, action: () => app.active && app.reconnect(app.active) },
        { label: tr("Ouvrir une session SFTP séparée"), icon: "sftp", disabled: app.active?.session.kind !== "ssh", action: () => app.active && app.openSeparateSftp(app.active) },
        { label: tr("Fermer l'onglet"), icon: "close", shortcut: sc("closeTab"), disabled: !app.active, action: () => app.active && app.closeTab(app.active) },
        { sep: true },
        { label: tr("Quitter"), icon: "exit", action: quit },
      ],
    },
    {
      label: tr("Sessions"),
      items: () => [
        { label: tr("Nouvelle session"), icon: "session", shortcut: sc("newSession"), action: () => app.newSession() },
        { label: tr("Nouveau dossier"), icon: "newfolder", action: () => app.newFolder("") },
        { label: tr("Connexion rapide…"), icon: "search", action: focusQuick },
        { sep: true },
        { label: tr("Importer des sessions (MobaXterm, PuTTY, OpenSSH)…"), icon: "download", action: () => (app.showImport = true) },
        { label: tr("Exporter la configuration…"), icon: "upload", action: () => app.exportConfig() },
        { label: tr("Importer une configuration Orbiterm…"), icon: "download", action: () => app.importConfig() },
        { sep: true },
        ...sessionItems(),
      ],
    },
    { label: tr("Affichage"), items: viewItems },
    {
      label: tr("Serveur X"),
      items: () => [
        { label: tr("Démarrer le serveur X"), icon: "xserver", disabled: !!app.xserver?.running, action: () => app.toggleX() },
        { label: tr("Arrêter le serveur X"), icon: "xserver_off", disabled: !(app.xserver?.running && app.xserver.owned), action: () => app.toggleX() },
        { sep: true },
        { label: xInfo(), disabled: true },
      ],
    },
    {
      label: tr("Outils"),
      items: () => [
        ...app.shells.map((sh) => ({
          label: sh.label,
          icon: sh.id.startsWith("wsl:") ? "wsl" : "shell",
          action: () => app.startLocalTerminal(sh.id),
        })),
        { sep: true },
        { label: tr("Éditeur de texte (nouveau fichier)"), icon: "edit", action: () => app.openEditor("") },
        { label: tr("Ouvrir un fichier dans l'éditeur…"), icon: "file", shortcut: sc("openEditor"), action: openInEditor },
        { label: tr("Comparer deux fichiers…"), icon: "split", action: () => app.openDiff("", "", "files") },
        { label: tr("Comparer deux dossiers…"), icon: "folder", action: () => app.openDiff("", "", "dirs") },
        { label: tr("Générateur de clés SSH…"), icon: "key", action: () => (app.netTool = "keygen") },
        { sep: true },
        ...netItems(),
        { sep: true },
        ...serverItems(),
      ],
    },
    {
      label: tr("Paramètres"),
      items: () => [
        { label: tr("Configuration…"), icon: "settings", action: () => (app.showSettings = true) },
        { label: tr("Gestion des mots de passe…"), icon: "key", action: () => (app.showPasswords = true) },
        { label: tr("Importer des sessions…"), icon: "download", action: () => (app.showImport = true) },
        { sep: true },
        { label: tr("Exporter la configuration…"), icon: "upload", action: () => app.exportConfig() },
        { label: tr("Importer une configuration Orbiterm…"), icon: "download", action: () => app.importConfig() },
        { sep: true },
        { label: tr("Afficher la barre latérale"), checked: app.prefs.sidebar, action: () => togglePref("sidebar") },
      ],
    },
    { label: tr("Macros"), items: macroItems },
    {
      label: tr("Aide"),
      items: () => [
        { label: tr("Raccourcis clavier"), icon: "keyboard", action: () => (shortcuts = true) },
        { sep: true },
        { label: tr("Rechercher les mises à jour…"), icon: "refresh", action: runUpdateCheck },
        { label: tr("À propos d'Orbiterm"), icon: "info", action: () => (about = true) },
      ],
    },
  ]);

  async function openInEditor() {
    const picked = await openDialog({ multiple: true, directory: false, title: tr("Ouvrir dans l'éditeur") });
    for (const f of Array.isArray(picked) ? picked : picked ? [picked] : []) app.openEditor(f);
  }

  function netItems(): MenuItem[] {
    return [
      { label: tr("Scanner de ports…"), icon: "scan", action: () => (app.netTool = "scan") },
      { label: tr("Ports ouverts / connexions…"), icon: "ports", action: () => (app.netTool = "ports") },
      { label: tr("Wake-on-LAN…"), icon: "wol", action: () => (app.netTool = "wol") },
      { label: tr("Gestionnaire de tunnels SSH"), icon: "tunnel", action: openTunnels },
    ];
  }

  const SERVER_LABELS: Array<[ServerKind, string, string]> = [
    ["http", tk("Serveur HTTP"), "web"],
    ["tftp", tk("Serveur TFTP"), "network"],
    ["ftp", tk("Serveur FTP"), "ftp"],
    ["ssh", tk("Serveur SSH/SFTP"), "ssh"],
    ["telnet", tk("Serveur Telnet"), "telnet"],
    ["iperf", tk("Serveur Iperf"), "scan"],
    ["vnc", tk("Serveur VNC"), "vnc"],
  ];
  function serverItems(): MenuItem[] {
    return [
      { label: tr("Serveurs intégrés…"), icon: "servers", action: () => app.openServers() },
      ...SERVER_LABELS.map(([k, l, icon]) => {
        const s = app.servers.find((x) => x.config.kind === k);
        return { label: s?.running ? tr("{name} — actif (port {port})", { name: tr(l), port: s.port }) : tr(l), icon, checked: !!s?.running, action: () => app.openServers(k) } as MenuItem;
      }),
    ];
  }

  function dropMenu(ev: MouseEvent, items: MenuItem[]) {
    const r = (ev.currentTarget as HTMLElement).getBoundingClientRect();
    // from the icon rail the menu opens beside the button
    app.ctx = theme.modern ? { x: r.right + 8, y: r.top, items } : { x: r.left, y: r.bottom, items };
  }

  const toolsLeft: ToolButton[] = $derived([
    { id: "session", label: tr("Session"), icon: "session", title: tr("Nouvelle session (Ctrl+Maj+N)"), action: () => app.newSession() },
    {
      id: "servers",
      label: tr("Serveurs"),
      icon: "servers",
      title: tr("Serveurs intégrés (HTTP, TFTP, FTP, SSH)"),
      active: app.servers.some((s) => s.running),
      action: () => app.openServers(),
    },
    {
      id: "tools",
      label: tr("Outils"),
      icon: "tools",
      title: tr("Outils réseau"),
      action: (e: MouseEvent) => dropMenu(e, [...netItems(), { sep: true }, ...app.shells.map((sh) => ({ label: sh.label, icon: sh.id.startsWith("wsl:") ? "wsl" : "shell", action: () => app.startLocalTerminal(sh.id) }))]),
    },
    { id: "sessions", label: tr("Sessions"), icon: "sessions", title: tr("Sessions enregistrées"), action: (e: MouseEvent) => dropMenu(e, sessionItems()) },
    { id: "view", label: tr("Affichage"), icon: "view", action: (e: MouseEvent) => dropMenu(e, viewItems()) },
    { id: "split", label: tr("Split"), icon: "split", title: tr("Écran partagé"), active: app.split !== "single", action: (e: MouseEvent) => dropMenu(e, splitItems()) },
    {
      id: "multiexec",
      label: tr("MultiExec"),
      icon: "multiexec",
      title: tr("Saisie simultanée dans tous les terminaux"),
      active: app.multiExec,
      disabled: !app.tabs.length && !app.multiExec,
      action: () => app.toggleMultiExec(),
    },
    { id: "tunnel", label: tr("Tunnels"), icon: "tunnel", title: tr("Gestionnaire de tunnels SSH"), action: openTunnels },
    { id: "settings", label: tr("Paramètres"), icon: "settings", title: tr("Configuration"), action: () => (app.showSettings = true) },
    { id: "help", label: tr("Aide"), icon: "help", action: () => (about = true) },
  ]);
  /** foot of the icon rail (modern form): what the toolbar shows at a glance, the rest is in the menus */
  const railTools: ToolButton[] = $derived([
    ...["multiexec", "split", "servers", "tunnel", "settings"].flatMap((id) =>
      toolsLeft.filter((b) => !b.sep && b.id === id).map((b) => (id === "tunnel" ? { ...b, active: app.tunnels.some((t) => t.running) } : b)),
    ),
    { id: "menu", label: tr("Menu"), icon: "menu", active: menuShown, action: () => void (menuShown = !menuShown) },
  ]);
  const toolsRight: ToolButton[] = $derived([
    {
      id: "xserver",
      label: tr("Serveur X"),
      icon: app.xserver?.running ? "xserver" : "xserver_off",
      title: xInfo() + (app.xserver?.running ? "" : tr(" — cliquer pour démarrer")),
      active: !!app.xserver?.running,
      action: () => app.toggleX(),
    },
    { id: "exit", label: tr("Quitter"), icon: "exit", action: () => quit() },
  ]);

  function xInfo() {
    const x = app.xserver;
    if (!x || !x.kind) return x?.running ? tr("Serveur X actif (127.0.0.1:0)") : tr("Aucun serveur X installé (VcXsrv recommandé)");
    if (x.kind === "native") return tr("Serveur X du système ({display})", { display: x.display });
    return `${x.kind === "vcxsrv" ? "VcXsrv" : "Xming"} : ${x.running ? tr("actif sur {display}", { display: x.display }) : tr("arrêté")}`;
  }

  function openTunnels() {
    app.refreshTunnels();
    app.showTunnels = true;
  }

  async function showForwards(t: Tab) {
    if (!t.connId) return;
    const list = await api.termForwards(t.connId).catch(() => []);
    app.info(list.length ? list.map((f) => forwardLabel(f.forward, f.port)).join("\n") : tr("Aucune redirection de port sur cette session."));
  }

  async function quit() {
    const unsaved = app.tabs.filter((t) => t.dirty);
    if (unsaved.length) {
      const names = unsaved.map((t) => `« ${t.title} »`).join(", ");
      if (!(await app.confirm(tr("Modifications non enregistrées : {names}. Quitter sans enregistrer ?", { names })))) return;
      for (const t of unsaved) t.dirty = false;
    }
    const open = app.tabs.filter((t) => t.state === "open" && t.session.kind !== "editor" && t.session.kind !== "diff").length;
    if (open && app.prefs.confirmQuit && !(await app.confirm(tr("{n} session(s) ouverte(s). Quitter quand même ?", { n: open })))) return;
    await app.closeAllTabs();
    await getCurrentWindow().close();
  }

  function focusQuick() {
    app.sideTab = "sessions";
    app.prefs.sidebar = true;
    requestAnimationFrame(() => document.querySelector<HTMLInputElement>("[data-quick]")?.focus());
  }

  function tabMenu(e: MouseEvent, t: Tab) {
    e.preventDefault();
    app.activeKey = t.key;
    app.ctx = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: tr("Renommer l'onglet"), icon: "edit", action: () => app.renameTab(t) },
        { label: tr("Dupliquer l'onglet"), icon: "copy", disabled: t.session.kind === "editor" || t.session.kind === "diff", action: () => app.duplicateTab(t) },
        { label: tr("Reconnecter"), icon: "refresh", disabled: t.session.kind === "editor" || t.session.kind === "diff", action: () => app.reconnect(t) },
        {
          label: tr("Redirections de ports actives…"),
          icon: "tunnel",
          disabled: t.session.kind !== "ssh" || t.state !== "open",
          action: () => showForwards(t),
        },
        {
          label: tr("Ouvrir une session SFTP séparée"),
          icon: "sftp",
          disabled: t.session.kind !== "ssh",
          action: () => app.openSeparateSftp(t),
        },
        { sep: true },
        { label: tr("Fermer l'onglet"), icon: "close", action: () => app.closeTab(t) },
        {
          label: tr("Fermer les autres onglets"),
          disabled: app.tabs.length < 2,
          action: async () => {
            for (const o of app.tabs.filter((x) => x.key !== t.key)) await app.closeTab(o);
          },
        },
        { label: tr("Fermer tous les onglets"), action: () => app.closeAllTabs() },
      ],
    };
  }

  // ------------------------------------------------------------ sidebar resize
  function startResize(e: PointerEvent) {
    const startX = e.clientX;
    const startW = app.prefs.sidebarWidth;
    const move = (ev: PointerEvent) => (app.prefs.sidebarWidth = Math.min(600, Math.max(180, startW + ev.clientX - startX)));
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      app.savePrefs();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  // shortcut labels of the menus: the user's own (Aide → Raccourcis clavier)
  const sc = (id: ActionId) => menuLabel(app.prefs.keys, id, IS_WINDOWS);

  // copy / paste / search belong to the terminal that has the keyboard (Terminal.svelte)
  const PAGE_ACTIONS: Partial<Record<ActionId, () => void>> = {
    closeTab: () => app.active && app.closeTab(app.active),
    newTerminal: () => app.startLocalTerminal(),
    openEditor: () => openInEditor(),
    newSession: () => app.newSession(),
    sidebar: () => togglePref("sidebar"),
    zoomIn: () => term()?.zoom(1),
    zoomOut: () => term()?.zoom(-1),
    zoomReset: () => term()?.zoom(0),
    nextTab: () => app.nextTab(1),
    prevTab: () => app.nextTab(-1),
    fullscreen: () => toggleFullscreen(),
  };

  function keys(e: KeyboardEvent) {
    if (shortcuts) return; // the shortcuts dialog is open (it may be recording a key)
    const id = actionOf(app.prefs.keys, e);
    const run = id && PAGE_ACTIONS[id];
    if (!run) return;
    e.preventDefault();
    run();
  }

  // ------------------------------------------------------------ split screen
  const splitOn = $derived(app.split !== "single");

  function paneRect(i: number) {
    const n = Math.max(1, app.slots);
    const cols = app.split === "v2" || app.split === "grid4" ? 2 : app.split === "h2" ? 1 : Math.ceil(Math.sqrt(n));
    const rows = Math.max(1, Math.ceil(n / cols));
    const c = i % cols;
    const r = Math.floor(i / cols);
    return `left:${(c * 100) / cols}%;top:${(r * 100) / rows}%;width:${100 / cols}%;height:${100 / rows}%`;
  }

  $effect(() => {
    // re-run on tab list / active tab / layout changes
    void app.tabs.map((t) => t.key).join();
    void app.activeKey;
    void app.split;
    untrack(() => app.syncPanes());
  });

  // thème de l'interface (clair / sombre / suivre le système)
  let systemDark = $state(typeof matchMedia !== "undefined" && matchMedia("(prefers-color-scheme: dark)").matches);
  $effect(() => {
    const mq = matchMedia("(prefers-color-scheme: dark)");
    const on = (e: MediaQueryListEvent) => (systemDark = e.matches);
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  });
  $effect(() => {
    const known = themeOf(app.prefs.uiTheme);
    const dark = known.dark ?? systemDark;
    const root = document.documentElement;
    // data-theme keeps the light / dark family, data-skin selects a palette, data-form the shapes
    root.dataset.theme = dark ? "dark" : "light";
    if (known.skin) root.dataset.skin = known.skin;
    else delete root.dataset.skin;
    if (known.modern) root.dataset.form = "modern";
    else delete root.dataset.form;
    theme.dark = dark;
    theme.modern = known.modern;
    theme.term = terminalOf(known, dark);
    getCurrentWindow().setTheme(known.dark === null ? null : dark ? "dark" : "light").catch(() => {});
  });

  /** something goes on that must stay in sight: the modern form shows the status bar only then */
  const running = $derived(!!app.recording || app.multiExec || app.tunnels.some((t) => t.running) || app.servers.some((s) => s.running));

  const stateLabel: Record<string, string> = {
    get connecting() { return tr("connexion…"); },
    get open() { return tr("connecté"); },
    get closed() { return tr("terminé"); },
    get error() { return tr("erreur"); },
  };

  // interface language (French / English / the system's)
  $effect(() => {
    const lang = resolveLang(app.prefs.uiLang);
    i18n.lang = lang;
    document.documentElement.lang = lang;
    api.setLang(lang).catch(() => {});
  });

  // clock of the reconnection countdowns; a long gap between two ticks means the computer slept
  let now = $state(Date.now());

  onMount(() => {
    const unsubs: Array<() => void> = [];
    startBus();
    app.init();
    const updTimer = setTimeout(startupUpdateCheck, 5000);
    unsubs.push(() => clearTimeout(updTimer));
    // "check now" button of the settings
    window.addEventListener("orbiterm-update-check", runUpdateCheck);
    unsubs.push(() => window.removeEventListener("orbiterm-update-check", runUpdateCheck));
    listen<HostKeyPrompt>("hostkey-prompt", (e) => app.hostKeys.push(e.payload)).then((u) => unsubs.push(u));
    listen<AuthPrompt>("auth-prompt", (e) => app.authAsks.push({ ...e.payload, answers: e.payload.prompts.map(() => "") })).then((u) =>
      unsubs.push(u),
    );
    // not answered in time: the connection has given up, the dialog goes away
    listen<string>("auth-prompt-expired", (e) => {
      app.authAsks = app.authAsks.filter((a) => a.request_id !== e.payload);
    }).then((u) => unsubs.push(u));
    unsubs.push(onConnectionClosed((connId, reason, ended, lost) => app.onConnectionClosed(connId, reason, ended, lost)));
    // X server and standalone tunnels can change outside the app
    const poll = setInterval(() => {
      app.refreshX();
      if (app.tunnels.some((t) => t.running) || app.showTunnels) app.refreshTunnels();
      if (!app.showServers) app.refreshServers();
    }, 5000);
    unsubs.push(() => clearInterval(poll));
    const clock = setInterval(() => {
      const t = Date.now();
      const slept = t - now > 20000;
      now = t;
      if (slept) app.onWake(true);
    }, 1000);
    unsubs.push(() => clearInterval(clock));
    // network back (Wi-Fi reconnected): planned reconnections go now
    const online = () => app.onWake(false);
    window.addEventListener("online", online);
    unsubs.push(() => window.removeEventListener("online", online));
    return () => unsubs.forEach((u) => u());
  });
</script>

<svelte:window onkeydown={keys} />

<div class="app">
  {#if theme.modern ? menuShown : app.prefs.menubar}<MenuBar {menus} />{/if}
  {#if app.prefs.toolbar && !theme.modern}<Toolbar left={toolsLeft} right={toolsRight} />{/if}

  <div class="work">
    <Sidebar tools={railTools} />
    {#if app.prefs.sidebar}
      <div class="splitter" role="separator" aria-orientation="vertical" onpointerdown={startResize}></div>
    {/if}

    <main>
      <div class="tabbar" role="tablist">
        <button
          class="tab home"
          class:on={app.activeKey === HOME}
          role="tab"
          aria-selected={app.activeKey === HOME}
          title={tr("Accueil")}
          data-tab="home"
          onclick={() => (app.activeKey = HOME)}
        >
          <Icon name="home" size={16} />
        </button>
        {#each app.tabs as t, i (t.key)}
          <div
            class="tab"
            class:on={t.key === app.activeKey}
            role="tab"
            tabindex="0"
            aria-selected={t.key === app.activeKey}
            title={describe(t.session)}
            data-tab={t.title}
            onclick={() => (app.activeKey = t.key)}
            onkeydown={(e) => e.key === "Enter" && (app.activeKey = t.key)}
            onauxclick={(e) => e.button === 1 && app.closeTab(t)}
            oncontextmenu={(e) => tabMenu(e, t)}
          >
            <span class="dot {t.state}"></span>
            <Icon name={protocol(t.session.kind).icon} size={15} />
            <span class="tname">{i + 1}. {t.title}{#if t.dirty}<span class="dirty" title={tr("Modifications non enregistrées")}> ●</span>{/if}</span>
            <button
              class="x"
              title={tr("Fermer (Ctrl+Maj+W)")}
              aria-label={tr("Fermer l'onglet")}
              onclick={(e) => {
                e.stopPropagation();
                app.closeTab(t);
              }}><Icon name="close" size={11} /></button
            >
          </div>
        {/each}
        <button class="tab plus" title={tr("Nouveau terminal local (Ctrl+Maj+T)")} aria-label={tr("Nouveau terminal local")} onclick={() => app.startLocalTerminal()}>
          <Icon name="plus" size={14} />
        </button>
      </div>

      {#if app.multiExec}
        <div class="mebar" data-multiexec>
          <Icon name="multiexec" size={16} />
          <span>
            <b>MultiExec</b> — {tr("ce que tu tapes est envoyé à {n} terminal(aux). Décoche un terminal pour l'exclure.", { n: app.targets().length })}
          </span>
          <button onclick={() => app.toggleMultiExec()}>{tr("Quitter MultiExec")}</button>
        </div>
      {/if}

      <div class="terms" class:split={splitOn}>
        <div class="termwrap" class:hide={app.activeKey !== HOME}><HomeTab /></div>
        {#if splitOn && app.activeKey !== HOME}
          {#each { length: Math.max(0, app.slots - app.panes.length) } as _, j (j)}
            <div class="termwrap pane empty" style={paneRect(app.panes.length + j)}>
              <span>{tr("Sélectionne un onglet pour l'afficher ici")}</span>
            </div>
          {/each}
        {/if}
        {#each app.tabs as t (t.key)}
          {@const pi = splitOn ? app.panes.indexOf(t.key) : -1}
          {@const view = viewOf(t.session)}
          {@const shown = app.activeKey !== HOME && (splitOn ? pi >= 0 : t.key === app.activeKey)}
          <div
            class="termwrap"
            class:pane={splitOn}
            class:focus={splitOn && t.key === app.activeKey}
            class:hide={splitOn ? pi < 0 || app.activeKey === HOME : t.key !== app.activeKey}
            style={pi >= 0 ? paneRect(pi) : ""}
            data-conn={t.connId ?? ""}
            data-pane={pi >= 0 ? pi : null}
            onpointerdowncapture={() => splitOn && (app.activeKey = t.key)}
          >
            {#if splitOn}
              <div class="phead">
                <span class="dot {t.state}"></span>
                <Icon name={protocol(t.session.kind).icon} size={13} />
                <span class="ptitle">{t.title}</span>
                {#if app.multiExec}
                  <label class="mechk" title={tr("Recevoir la saisie MultiExec")}>
                    <input type="checkbox" checked={app.meIncluded(t.key)} onchange={() => app.meToggle(t.key)} /> {tr("saisie")}
                  </label>
                {/if}
              </div>
            {/if}
            <div class="tbody" class:withhead={splitOn}>
              {#if view === "terminal"}
                {@const mon = app.prefs.sshMonitor && t.session.kind === "ssh" && !!t.connId && t.state === "open"}
                {@const tbar = app.prefs.termBar && protocol(t.session.kind).remote}
                {#if tbar}<div class="ttop"><TermBar tab={t} /></div>{/if}
                <div class="tmain" class:withinfo={mon} class:withbar={tbar}>
                  <Terminal
                    tabKey={t.key}
                    connId={t.connId}
                    settings={t.session.terminal}
                    active={t.key === app.activeKey}
                    status={t.status}
                    prefs={app.prefs}
                    oninput={(d) => app.onInput(t.key, d)}
                  />
                </div>
                {#if mon && t.connId}
                  <div class="tinfo"><RemoteInfo connId={t.connId} visible={shown} /></div>
                {/if}
              {:else if view === "files"}
                {#if t.connId && t.state === "open"}
                  <FilesView connId={t.connId} visible={shown} source={`${t.session.username ? t.session.username + "@" : ""}${t.session.host}`} />
                {:else if t.state === "connecting"}
                  <div class="viewmsg">{t.status || tr("Connexion…")}</div>
                {/if}
              {:else if view === "vnc"}
                <VncView tab={t} active={t.key === app.activeKey} />
              {:else if view === "rdp"}
                {#if t.connId}
                  <RdpView tab={t} active={t.key === app.activeKey} />
                {:else}
                  <div class="viewmsg">{t.status || tr("Connexion au bureau à distance…")}</div>
                {/if}
              {:else if view === "external"}
                <ExternalView tab={t} />
              {:else if view === "browser"}
                <BrowserView tab={t} visible={shown} />
              {:else if view === "editor"}
                <EditorView tab={t} visible={shown} />
              {:else if view === "diff"}
                <DiffView tab={t} />
              {/if}
              {#if t.retry}
                <div class="overlay retry" data-retry>
                  <div class="retrymsg">
                    <b>{t.retry.at ? tr("Connexion perdue") : tr("Reconnexion…")}</b>
                    <span>{t.retry.at ? tr("Nouvelle tentative dans {s} s (essai {n})", { s: Math.max(0, Math.ceil((t.retry.at - now) / 1000)), n: t.retry.attempt }) : tr("essai {n}", { n: t.retry.attempt })}{t.retry.reason ? ` · ${t.retry.reason}` : ""}</span>
                  </div>
                  <button class="primary" disabled={!t.retry.at} onclick={() => app.retryNow(t)}><Icon name="refresh" size={14} /> {tr("Reconnecter maintenant")}</button>
                  <button onclick={() => app.cancelRetry(t)} data-retry-cancel>{tr("Annuler")}</button>
                </div>
              {:else if (t.state === "closed" || t.state === "error") && view !== "external" && view !== "browser" && view !== "editor" && view !== "diff"}
                <div class="overlay">
                  <button class="primary" onclick={() => app.reconnect(t)}><Icon name="refresh" size={14} /> {tr("Redémarrer la session")}</button>
                  <button onclick={() => app.closeTab(t)}>{tr("Fermer l'onglet")}</button>
                </div>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    </main>
  </div>

  {#if app.prefs.statusbar && (!theme.modern || running)}
    <footer class="status">
      <span class="cell"><Logo size={14} /> Orbiterm {VERSION}</span>
      <span class="cell grow">
        {#if app.active}
          <Icon name={protocol(app.active.session.kind).icon} size={13} />
          {describe(app.active.session)} — {app.active.session.kind === "editor" || app.active.session.kind === "diff" ? (app.active.dirty ? tr("modifié") : tr("enregistré")) : stateLabel[app.active.state]}
        {:else}
          {tr("Accueil")}
        {/if}
      </span>
      {#if app.recording}
        <button class="cell link rec" title={tr("Arrêter l'enregistrement de la macro")} onclick={() => app.stopRecording()}>
          ● {tr("Enregistrement macro ({n})", { n: app.recording.steps.length })}
        </button>
      {/if}
      {#if app.multiExec}<span class="cell"><Icon name="multiexec" size={13} /> MultiExec</span>{/if}
      <span class="cell">{tr("{t} onglet(s) · {s} session(s) enregistrée(s)", { t: app.tabs.length, s: app.store.sessions.length })}</span>
      {#if app.tunnels.some((t) => t.running)}
        <button class="cell link" title={tr("Gestionnaire de tunnels")} onclick={openTunnels}>
          <Icon name="tunnel" size={13} /> {tr("{n} tunnel(s) actif(s)", { n: app.tunnels.filter((t) => t.running).length })}
        </button>
      {/if}
      {#if app.servers.some((s) => s.running)}
        <button class="cell link" title={tr("Serveurs intégrés")} onclick={() => app.openServers(app.servers.find((s) => s.running)?.config.kind)} data-status-servers>
          <Icon name="servers" size={13} />
          {app.servers.filter((s) => s.running).map((s) => s.config.kind.toUpperCase() + " :" + s.port).join(" · ")}
        </button>
      {/if}
      <button class="cell link" title={xInfo()} onclick={() => app.toggleX()}>
        <Icon name={app.xserver?.running ? "xserver" : "xserver_off"} size={13} /> X {app.xserver?.running ? tr("actif") : tr("arrêté")}
      </button>
    </footer>
  {/if}
</div>

<ContextMenu />

{#if app.editing}
  <SessionDialog session={app.editing} />
{/if}

{#if app.showTunnels}
  <TunnelManager />
{/if}

{#if app.showServers}
  <ServersDialog />
{/if}

{#if app.netTool === "scan"}
  <PortScanner />
{:else if app.netTool === "ports"}
  <OpenPorts />
{:else if app.netTool === "wol"}
  <WakeOnLan />
{:else if app.netTool === "keygen"}
  <KeyGenerator />
{/if}

{#if app.showPasswords}
  <PasswordsDialog />
{/if}
{#if app.showSettings}
  <SettingsDialog />
{/if}

{#if app.showImport}
  <ImportDialog />
{/if}

<Prompts />

{#if about}
  <Modal title={tr("À propos d'Orbiterm")} onclose={() => (about = false)} width="440px">
    <div class="msg">
      <Logo size={56} />
      <div>
        <p><b>Orbiterm {VERSION}</b></p>
        <p>{tr("Terminal multi-protocoles pour Windows et Linux : SSH, SFTP, Telnet, Rlogin, port série, Mosh, shells locaux et WSL.")}</p>
        <p class="muted">Tauri 2 · Rust · Svelte · xterm.js</p>
        <p class="upd" data-update>
          {#if upd.state === "checking"}
            {tr("Recherche de mises à jour…")}
          {:else if upd.state === "error"}
            <span class="error">{tr("Vérification impossible : {msg}", { msg: upd.msg ?? "" })}</span>
            <button class="link" onclick={runUpdateCheck} data-update-again>{tr("Réessayer")}</button>
          {:else if upd.state === "done" && upd.info?.newer}
            <b>{tr("Version {v} disponible.", { v: upd.info.latest })}</b>
            <button class="link" onclick={() => ((about = false), (offer = upd.info!))} data-update-open>{tr("Mettre à jour…")}</button>
          {:else if upd.state === "done"}
            {tr("Orbiterm est à jour.")}
            <button class="link" onclick={runUpdateCheck} data-update-again>{tr("Rechercher à nouveau")}</button>
          {:else}
            <button class="link" onclick={runUpdateCheck}>{tr("Rechercher les mises à jour")}</button>
          {/if}
        </p>
      </div>
    </div>
    {#snippet actions()}
      <button class="primary dlg" onclick={() => (about = false)}>OK</button>
    {/snippet}
  </Modal>
{/if}

{#if offer}
  <UpdateDialog
    info={offer}
    current={current()}
    onclose={() => (offer = null)}
    onskip={() => {
      app.prefs.updateSkip = offer!.latest;
      app.savePrefs();
      offer = null;
    }}
  />
{/if}

{#if shortcuts}
  <ShortcutsDialog onclose={() => (shortcuts = false)} />
{/if}

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }
  .work {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .splitter {
    width: 4px;
    cursor: col-resize;
    background: var(--chrome);
    border-left: 1px solid var(--chrome-border);
    border-right: 1px solid var(--chrome-border);
  }
  main {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .tabbar {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    background: var(--chrome);
    border-bottom: 1px solid var(--chrome-border);
    overflow-x: auto;
    overflow-y: hidden;
    height: 32px;
    padding: 4px 4px 0;
    flex: 0 0 auto;
  }
  .tabbar::-webkit-scrollbar {
    height: 0;
  }
  .tab {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 27px;
    padding: 0 4px 0 10px;
    border: 1px solid transparent;
    border-bottom: none;
    border-radius: 6px 6px 0 0;
    background: transparent;
    cursor: default;
    white-space: nowrap;
    color: var(--text);
    box-sizing: border-box;
  }
  .tab:hover {
    background: var(--hover);
  }
  .tab.on {
    background: var(--panel);
    border-color: var(--chrome-border);
    margin-bottom: -1px;
    height: 28px;
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .tab.home,
  .tab.plus {
    padding: 0 8px;
  }
  .tab.plus {
    background: none;
    border-color: transparent;
  }
  .tname {
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tname .dirty {
    color: var(--accent);
  }
  .x {
    border: none;
    background: none;
    padding: 3px;
    color: var(--muted);
    border-radius: 2px;
  }
  .x:hover:not(:disabled) {
    background: var(--danger);
    color: #fff;
    border: none;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--muted);
  }
  .dot.open {
    background: var(--ok);
  }
  .dot.connecting {
    background: var(--warn);
  }
  .dot.error,
  .dot.closed {
    background: var(--danger);
  }
  .terms {
    position: relative;
    flex: 1;
    min-height: 0;
    background: var(--terms-bg);
  }
  .termwrap {
    position: absolute;
    inset: 0;
  }
  .tbody {
    position: absolute;
    inset: 0;
  }
  .tbody.withhead {
    top: 20px;
  }
  .tmain {
    position: absolute;
    inset: 0;
  }
  .tmain.withinfo {
    bottom: 23px;
  }
  .tmain.withbar {
    top: 31px;
  }
  .ttop {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
  }
  .tinfo {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
  }
  .viewmsg {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--panel);
    color: var(--muted);
  }
  .termwrap.pane {
    inset: auto;
    box-sizing: border-box;
    border: 1px solid var(--chrome-border-dark);
  }
  .termwrap.pane.focus {
    border-color: var(--accent);
  }
  .termwrap.empty {
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
    background: var(--terms-bg);
  }
  .phead {
    display: flex;
    align-items: center;
    gap: 5px;
    height: 20px;
    padding: 0 6px;
    background: var(--pane-head);
    color: var(--text);
    font-size: 11.5px;
    user-select: none;
  }
  .pane.focus .phead {
    background: var(--pane-head-on);
  }
  .ptitle {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mechk {
    display: flex;
    align-items: center;
    gap: 3px;
  }
  .mechk input {
    margin: 0;
  }
  .mebar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 8px;
    background: var(--warn-bg);
    border-bottom: 1px solid var(--warn-border);
  }
  .mebar span {
    flex: 1;
  }
  .mebar button {
    padding: 1px 8px;
  }
  button.cell.rec {
    color: var(--danger);
  }
  .overlay {
    position: absolute;
    right: 16px;
    bottom: 16px;
    display: flex;
    gap: 8px;
  }
  .overlay.retry {
    /* above a full-screen remote desktop too */
    z-index: 950;
    position: fixed;
    left: 50%;
    right: auto;
    top: 40px;
    bottom: auto;
    transform: translateX(-50%);
    align-items: center;
    padding: 10px 14px;
    background: var(--panel);
    border: 1px solid var(--chrome-border);
    border-radius: 8px;
    box-shadow: 0 4px 14px var(--shadow);
  }
  .retrymsg {
    display: flex;
    flex-direction: column;
    margin-right: 8px;
  }
  .retrymsg span {
    color: var(--muted);
    font-size: 12px;
    max-width: 420px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status {
    display: flex;
    height: 22px;
    background: var(--chrome);
    border-top: 1px solid var(--chrome-border);
    font-size: 11.5px;
    color: var(--muted);
    user-select: none;
  }
  .cell {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 0 10px;
    border-right: 1px solid var(--chrome-border);
    white-space: nowrap;
  }
  .cell.grow {
    flex: 1;
    overflow: hidden;
  }
  button.cell {
    border: none;
    border-right: 1px solid var(--chrome-border);
    border-radius: 0;
    background: none;
    font-size: 11.5px;
    padding: 0 10px;
  }
  .msg p {
    white-space: pre-line;
  }
  .msg {
    display: flex;
    gap: 14px;
    align-items: flex-start;
  }
  .msg p {
    margin: 0 0 8px;
  }
  .msg p.upd {
    white-space: normal;
    border-top: 1px solid var(--border);
    padding-top: 8px;
  }
  button.link {
    background: none;
    border: none;
    padding: 0;
    color: var(--accent);
    text-decoration: underline;
    cursor: pointer;
    font: inherit;
  }
  .dlg {
    min-width: 90px;
    justify-content: center;
  }
</style>
