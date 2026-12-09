// Global application state shared by every component (Svelte 5 runes).
import type { CustomTheme } from "./termthemes";
import { i18n, resolveLang, tr, type LangPref } from "./i18n.svelte";
import {
  api,
  asApiError,
  describe,
  isLinked,
  LINKED_FOLDER,
  newSession,
  protocol,
  viewOf,
  type ApiError,
  type Folder,
  type HostKeyPrompt,
  type AuthPrompt,
  type LocalShell,
  type Macro,
  type MacroStep,
  type Session,
  type Store,
  type Tunnel,
  type TunnelStatus,
  type XServerStatus,
  type ServerKind,
  type ServerStatus,
} from "./api";
import type { KeyMap } from "./shortcuts";
import { hopLabel, jumpHops } from "./jumps";
import { onSessionsChanged } from "./bus";

import { terminals } from "./Terminal.svelte";

type Secrets = {
  password?: string;
  passphrase?: string;
  jump_password?: string;
  /** jump hosts n° 2 and next of a chain, by index (1 = second hop) */
  hop_passwords?: Record<number, string>;
  remember?: boolean;
};
import type { MenuItem } from "./MenuBar.svelte";

export type TabState = "connecting" | "open" | "closed" | "error";

export interface Tab {
  key: string;
  session: Session;
  title: string;
  connId: string | null;
  status: string;
  state: TabState;
  /** editor tabs: unsaved changes */
  dirty?: boolean;
  /** when the connection opened (ms), to tell a quick failure from a session the user quit */
  openedAt?: number;
  /** automatic reconnection in progress: next attempt at `at` (ms; 0 = attempt running) */
  retry?: { attempt: number; at: number; reason: string };
}

/** Delays between automatic reconnection attempts (s); the last one repeats. */
const RETRY_DELAYS = [2, 5, 15, 30, 60];

type TextAsk = {
  title: string;
  value: string;
  secret: boolean;
  check?: string;
  checked: boolean;
  resolve: (v: { value: string; checked: boolean } | null) => void;
};
type ConfirmAsk = { message: string; resolve: (v: boolean) => void };

export const HOME = "home";
/** Interface themes: "system" follows the OS between light and dark. */
export const UI_THEMES = [
  { id: "system", get label() { return tr("Suivre le système"); }, dark: null },
  { id: "light", get label() { return tr("Clair (crème)"); }, dark: false },
  { id: "dark", get label() { return tr("Sombre (brun)"); }, dark: true },
  { id: "cyber", get label() { return tr("Cyberpunk néon"); }, dark: true },
  { id: "graphite", get label() { return tr("Gris sombre (classique)"); }, dark: true },
  { id: "graphite-light", get label() { return tr("Gris clair (classique)"); }, dark: false },
  { id: "ascii", get label() { return tr("ASCII (texte, noir et gris)"); }, dark: true },
  { id: "sorciere", get label() { return tr("Sorcière verte (inspiré de C.C.)"); }, dark: true },
] as const;
export type UiTheme = (typeof UI_THEMES)[number]["id"];

export type SideTab = "sessions" | "tools" | "macros" | "sftp";

const RECENT_KEY = "orbiterm.recent";
const PREFS_KEY = "orbiterm.prefs";

export interface Prefs {
  sidebar: boolean;
  toolbar: boolean;
  menubar: boolean;
  statusbar: boolean;
  sidebarWidth: number;
  // général
  confirmQuit: boolean;
  defaultShell: string;
  // terminal (defaults for new sessions + behaviour of every terminal)
  termFont: string;
  termFontSize: number;
  termTheme: string;
  termScrollback: number;
  /** line height of every terminal (1 = font's own) */
  termLineHeight: number;
  /** extra space between characters, in pixels */
  termLetterSpacing: number;
  termFontWeight: string;
  termFontWeightBold: string;
  /** image drawn behind the terminals ("" = none): path on this computer */
  termBgImage: string;
  /** how the image fills the terminal */
  termBgFit: "cover" | "contain" | "center" | "repeat";
  /** opacity of the terminal's colour over the image (0-100) */
  termBgOpacity: number;
  /** colour themes made by the user (theme editor) */
  customThemes: CustomTheme[];
  /** system summary (logo + facts, like fastfetch) when a shell opens */
  termFetch: boolean;
  cursorStyle: "block" | "underline" | "bar";
  cursorBlink: boolean;
  copyOnSelect: boolean;
  rightClickPaste: boolean;
  visualBell: boolean;
  /** copy of every terminal session in a text file */
  termLog: boolean;
  /** folder of the session logs ("" = Documents/Orbiterm/journaux) */
  termLogDir: string;
  /** colours keywords (error, warning, ok…) in the terminals */
  termHighlight: boolean;
  /** SSH side browser follows the folder of the terminal */
  sftpFollow: boolean;
  /** SFTP / FTP tabs: explorer of this computer next to the remote files */
  localPane: boolean;
  localPaneWidth: number;
  /** last folder shown by the local explorer */
  localDir: string;
  // SSH
  keepalive: number;
  sshX11: boolean;
  sshCompression: boolean;
  sshSftp: boolean;
  /** show the hosts of ~/.ssh/config in the session tree (read live from the file) */
  sshConfigLive: boolean;
  /** information bar (CPU, RAM…) under SSH terminals */
  sshMonitor: boolean;
  /** welcome box (X11, compression, SFTP browser…) at the top of SSH terminals */
  sshBanner: boolean;
  /** log in with the keys of the SSH agents before asking for a password */
  sshAgent: boolean;
  /** forward the SSH agent to the servers */
  agentForward: boolean;
  /** private keys loaded into Orbiterm's agent at start-up */
  agentKeys: string[];
  /** bar above remote terminals (copy / paste, SFTP, close…) */
  termBar: boolean;
  // X11
  xAutoStart: boolean;
  // apparence de l'interface
  uiTheme: UiTheme;
  /** interface language: "auto" follows the system */
  uiLang: LangPref;
  /** look for a new version at start-up */
  updateCheck: boolean;
  /** version the user chose not to be told about again */
  updateSkip: string;
  /** close the tab and go back home when a session is quit normally (exit, logoff) */
  closeOnEnd: boolean;
  /** draw remote desktops with the GPU (WebGL); off = 2D canvas */
  rdpGpu: boolean;
  /** keyboard shortcuts the user changed (see shortcuts.ts), the others keep their default */
  keys: KeyMap;
}

export const DEFAULT_PREFS: Prefs = {
  sidebar: true,
  toolbar: true,
  menubar: true,
  statusbar: true,
  sidebarWidth: 280,
  confirmQuit: true,
  defaultShell: "",
  termFont: "Cascadia Mono, Consolas, 'DejaVu Sans Mono', monospace",
  termFontSize: 14,
  termTheme: "orbiterm",
  termScrollback: 10000,
  termLineHeight: 1,
  termLetterSpacing: 0,
  termFontWeight: "normal",
  termFontWeightBold: "bold",
  termBgImage: "",
  termBgFit: "cover",
  termBgOpacity: 80,
  customThemes: [],
  termFetch: true,
  cursorStyle: "block",
  cursorBlink: true,
  copyOnSelect: true,
  rightClickPaste: true,
  visualBell: false,
  termLog: false,
  termLogDir: "",
  termHighlight: true,
  sftpFollow: true,
  localPane: true,
  localPaneWidth: 460,
  localDir: "",
  updateCheck: true,
  updateSkip: "",
  closeOnEnd: true,
  rdpGpu: true,
  keys: {},
  keepalive: 30,
  sshBanner: true,
  sshX11: false,
  sshCompression: false,
  sshSftp: true,
  sshConfigLive: true,
  sshMonitor: true,
  sshAgent: true,
  agentForward: false,
  agentKeys: [],
  termBar: true,
  xAutoStart: true,
  uiTheme: "system",
  uiLang: "auto",
};

/** Screen layouts of the terminal area (Split button). */
export type SplitMode = "single" | "v2" | "h2" | "grid4" | "all";
export const SPLIT_LABELS: Record<SplitMode, string> = {
  get single() { return tr("Un seul terminal"); },
  get v2() { return tr("Deux terminaux côte à côte"); },
  get h2() { return tr("Deux terminaux l'un sur l'autre"); },
  get grid4() { return tr("Quatre terminaux (grille 2×2)"); },
  get all() { return tr("Tous les terminaux en mosaïque"); },
};
const SPLIT_SLOTS: Record<SplitMode, number> = { single: 1, v2: 2, h2: 2, grid4: 4, all: 0 };

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function loadJson<T>(key: string, fallback: T): T {
  try {
    const v = localStorage.getItem(key);
    return v ? { ...fallback, ...JSON.parse(v) } : fallback;
  } catch {
    return fallback;
  }
}

/** Columns of a new terminal, from the size of the tab area and the font (before the terminal
 *  exists and reports its real size). */
function guessCols(s: Session): number {
  const w = document.querySelector(".terms")?.getBoundingClientRect().width ?? 0;
  const size = s.terminal?.font_size || 14;
  if (!w) return 120;
  return Math.max(40, Math.floor((w - 24) / (size * 0.62 + (app.prefs.termLetterSpacing || 0))));
}

/** Prefs saved by older versions: adopt the new palette once. */
function migratePrefs(p: Prefs): Prefs {
  try {
    const raw = JSON.parse(localStorage.getItem(PREFS_KEY) ?? "{}");
    if (raw && !("uiTheme" in raw) && p.termTheme === "dark") p.termTheme = "orbiterm";
  } catch {
    /* ignore */
  }
  return p;
}

/** Recently opened sessions (saved or quick-connect), newest first. */
export interface Recent {
  session: Session;
  at: number;
}

class App {
  store: Store = $state({ version: 1, folders: [], sessions: [], tunnels: [], macros: [] });
  tabs: Tab[] = $state([]);
  activeKey: string = $state(HOME);
  sideTab: SideTab = $state("sessions");
  editing: Session | null = $state(null);
  shells: LocalShell[] = $state([]);
  recent: Recent[] = $state([]);
  /** Secrets typed in a tab (memory only, cleared when the tab closes). */
  private typedSecrets = new Map<string, Secrets>();
  /** Secrets to use for the first connection of a new tab. */
  private pendingSecrets = new Map<string, Secrets>();
  prefs: Prefs = $state(migratePrefs(loadJson(PREFS_KEY, DEFAULT_PREFS)));
  showSettings = $state(false);
  showPasswords = $state(false);
  menuOpen = $state(false);
  showImport = $state(false);

  // split screen
  split: SplitMode = $state("single");
  /** tab keys shown in the split panes, in pane order */
  panes: string[] = $state([]);
  private lastPane = 0;
  // MultiExec: typing in one terminal is sent to every included terminal
  multiExec = $state(false);
  meExcluded: string[] = $state([]);
  private splitBeforeMe: SplitMode = "single";
  // macro recording
  recording: { tabKey: string; steps: MacroStep[]; last: number } | null = $state(null);
  playing = $state(false);

  textAsk: TextAsk | null = $state(null);
  confirmAsk: ConfirmAsk | null = $state(null);
  alertText = $state("");
  infoText = $state("");
  hostKeys: HostKeyPrompt[] = $state([]);
  /** two-factor SSH questions, with the answers being typed */
  authAsks: (AuthPrompt & { answers: string[] })[] = $state([]);
  tunnels: TunnelStatus[] = $state([]);
  showTunnels = $state(false);
  servers: ServerStatus[] = $state([]);
  showServers = $state(false);
  serverFocus: ServerKind = $state("http");
  /** network tool window: port scanner, open ports, Wake-on-LAN */
  netTool: "scan" | "ports" | "wol" | "keygen" | null = $state(null);
  xserver: XServerStatus | null = $state(null);
  /** Open context menu (right click), if any. */
  ctx: { x: number; y: number; items: MenuItem[] } | null = $state(null);

  active = $derived(this.tabs.find((t) => t.key === this.activeKey) ?? null);
  /** Something is drawn above the tab area (native browser webviews must hide). */
  overlay = $derived(
    !!this.ctx || !!this.editing || !!this.textAsk || !!this.confirmAsk || !!this.alertText || !!this.infoText ||
      this.showSettings || this.showPasswords || this.showImport || this.showTunnels || this.showServers || !!this.netTool || this.menuOpen || this.hostKeys.length > 0 || this.authAsks.length > 0,
  );
  /** SFTP side tab exists only while the active terminal is a live SSH connection. */
  hasSftp = $derived(
    !!this.active &&
      this.active.state === "open" &&
      !!this.active.connId &&
      this.active.session.kind === "ssh" &&
      this.active.session.sftp_enabled,
  );

  constructor() {
    // language known before the first component is drawn (the main page then follows the setting)
    i18n.lang = resolveLang(this.prefs.uiLang);
    try {
      this.recent = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
    } catch {
      this.recent = [];
    }
  }

  savePrefs() {
    try {
      localStorage.setItem(PREFS_KEY, JSON.stringify($state.snapshot(this.prefs)));
    } catch {
      /* private mode */
    }
  }

  // ------------------------------------------------------------ dialogs
  ask(title: string, initial = "", secret = false, check?: string, checked = false) {
    return new Promise<{ value: string; checked: boolean } | null>((resolve) => {
      this.textAsk = { title, value: initial, secret, check, checked, resolve };
    });
  }
  closeAsk(ok: boolean) {
    const t = this.textAsk;
    if (!t) return;
    this.textAsk = null;
    t.resolve(ok ? { value: t.value, checked: t.checked } : null);
  }
  askText = async (title: string, initial: string) => {
    const r = await this.ask(title, initial);
    return r?.value.trim() || null;
  };
  confirm = (message: string) =>
    new Promise<boolean>((resolve) => {
      this.confirmAsk = { message, resolve };
    });
  closeConfirm(v: boolean) {
    const c = this.confirmAsk;
    this.confirmAsk = null;
    c?.resolve(v);
  }
  alert(m: string) {
    this.alertText = m;
  }
  info(m: string) {
    this.infoText = m;
  }

  // ------------------------------------------------------------ sessions
  /** Saves sessions, folders, macros, tunnels and the interface settings in one file (no passwords). */
  async exportConfig() {
    const { save } = await import("@tauri-apps/plugin-dialog");
    const day = new Date().toISOString().slice(0, 10);
    try {
      const path = await save({
        title: tr("Exporter la configuration"),
        defaultPath: `orbiterm-config-${day}.json`,
        filters: [{ name: tr("Configuration Orbiterm"), extensions: ["json"] }],
      });
      if (!path) return;
      await api.configExport(path, $state.snapshot(this.prefs));
      const n = this.store.sessions.length;
      this.info(tr("Configuration exportée ({n} session(s), sans les mots de passe) :", { n }) + `\n${path}`);
    } catch (e) {
      this.alert(asApiError(e).message);
    }
  }

  /**
   * Writes sessions in a file (no passwords): the folder `what.folder` with all it contains
   * ("" = every session), or the sessions `what.sessions`. `name` = proposed file name.
   */
  async exportSessions(what: { sessions?: string[]; folder?: string }, name = "sessions") {
    const pick = (window as unknown as { __orbitermSessionFile?: string }).__orbitermSessionFile; // tests
    let path: string | null | undefined = pick;
    try {
      if (!path) {
        const { save } = await import("@tauri-apps/plugin-dialog");
        const safe = name.replace(/[\\/:*?"<>|]+/g, "_").trim() || "sessions";
        path = await save({
          title: tr("Exporter des sessions"),
          defaultPath: `orbiterm-${safe}.json`,
          filters: [{ name: tr("Sessions Orbiterm"), extensions: ["json"] }],
        });
      }
      if (!path) return;
      const n = await api.sessionsExport(path, what.sessions ?? [], what.folder ?? null);
      this.info(tr("{n} session(s) exportée(s) (sans les mots de passe) :", { n }) + `\n${path}`);
    } catch (e) {
      this.alert(asApiError(e).message);
    }
  }

  /** Adds the sessions of a file under the folder `folder` ("" = root); nothing is replaced. */
  async importSessions(folder = "") {
    const pick = (window as unknown as { __orbitermSessionFile?: string }).__orbitermSessionFile; // tests
    let path: string | string[] | null | undefined = pick;
    if (!path) {
      const { open } = await import("@tauri-apps/plugin-dialog");
      path = await open({ title: tr("Importer des sessions"), multiple: false, directory: false, filters: [{ name: tr("Sessions Orbiterm"), extensions: ["json"] }] });
    }
    if (!path || Array.isArray(path)) return;
    try {
      const st = await api.sessionsImport(path, folder);
      await this.reload();
      let msg = tr("Ajouté : {s} session(s), {f} dossier(s).", { s: st.sessions, f: st.folders });
      if (st.skipped) msg += "\n" + tr("{n} élément(s) déjà présent(s), non dupliqué(s).", { n: st.skipped });
      if (st.sessions) msg += "\n" + tr("Les mots de passe seront demandés à la première connexion.");
      this.info(msg);
    } catch (e) {
      this.alert(asApiError(e).message);
    }
  }

  /** Adds the content of an exported configuration (nothing is replaced or deleted). */
  async importConfig() {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({ title: tr("Importer une configuration"), multiple: false, directory: false, filters: [{ name: tr("Configuration Orbiterm"), extensions: ["json"] }] });
    if (!path || Array.isArray(path)) return;
    try {
      const r = await api.configImport(path);
      await this.reload();
      const st = r.stats;
      const parts = [
        tr("{n} session(s)", { n: st.sessions }),
        tr("{n} dossier(s)", { n: st.folders }),
        tr("{n} macro(s)", { n: st.macros }),
        tr("{n} tunnel(s)", { n: st.tunnels }),
      ];
      let msg = tr("Ajouté : {list}.", { list: parts.join(", ") });
      if (st.skipped) msg += "\n" + tr("{n} élément(s) déjà présent(s), non dupliqué(s).", { n: st.skipped });
      msg += "\n" + tr("Les mots de passe seront demandés à la première connexion.");
      if (r.prefs && (await this.confirm(`${msg}\n\n${tr("Appliquer aussi les paramètres de l'interface contenus dans le fichier ?")}`))) {
        // folders and programs of the other computer are kept from this one
        const { defaultShell, termLogDir, sidebarWidth } = this.prefs;
        Object.assign(this.prefs, { ...DEFAULT_PREFS, ...this.prefs, ...r.prefs, defaultShell, termLogDir, sidebarWidth });
        this.savePrefs();
      } else if (!r.prefs) this.info(msg);
    } catch (e) {
      this.alert(asApiError(e).message);
    }
  }

  async reload() {
    const st = await api.sessionsLoad();
    if (this.prefs.sshConfigLive === false) {
      st.folders = st.folders.filter((f) => f.id !== LINKED_FOLDER);
      st.sessions = st.sessions.filter((x) => !isLinked(x.id));
    }
    this.store = st;
  }

  async init() {
    await this.reload().catch((e) => this.alert(asApiError(e).message));
    // ~/.ssh/config changed (or a file it includes): its hosts are read again
    await onSessionsChanged(() => this.reload().catch(() => {})).catch(() => {});
    this.shells = await api.localShells().catch(() => []);
    await this.refreshX();
    await this.refreshTunnels();
    await this.refreshServers();
    // keys loaded into Orbiterm's SSH agent at start-up (passphrase asked once)
    for (const k of this.prefs.agentKeys ?? []) await this.loadAgentKey(k, true);
    // tunnels marked "start automatically"
    for (const t of this.tunnels.filter((x) => x.autostart && !x.running)) {
      await this.startTunnel(t, true);
    }
  }

  /** Loads a private key into Orbiterm's SSH agent, asking for its passphrase if needed. */
  async loadAgentKey(path: string, quiet = false): Promise<boolean> {
    let pass: string | undefined;
    for (;;) {
      try {
        await api.agentAdd(path, pass);
        return true;
      } catch (e) {
        const err = asApiError(e);
        const wrong = /phrase secrète incorrecte|wrong passphrase/i.test(err.message);
        if (err.kind !== "need_passphrase" && !wrong) {
          if (!quiet) this.alert(err.message);
          else this.info(tr("Agent SSH : {path} — {msg}", { path, msg: err.message }));
          return false;
        }
        const name = path.split(/[\\/]/).pop();
        const r = await this.ask(`${wrong ? tr("⚠ Phrase secrète incorrecte — ") : ""}${tr("Agent SSH : phrase secrète de {name}", { name: name ?? "" })}`, "", true);
        if (!r) return false;
        pass = r.value;
      }
    }
  }

  // ------------------------------------------------------------ X server
  async refreshX() {
    this.xserver = await api.xserverStatus().catch(() => null);
  }

  async toggleX() {
    try {
      this.xserver = this.xserver?.running && this.xserver.owned ? await api.xserverStop() : await api.xserverStart();
      if (this.xserver?.running && !this.xserver.owned && this.xserver.kind !== "native")
        this.info(tr("Un serveur X tourne déjà sur ce poste (127.0.0.1:0) : il sera utilisé pour la redirection X11."));
    } catch (e) {
      this.alert(asApiError(e).message);
    }
  }

  // ------------------------------------------------------------ built-in servers
  async refreshServers() {
    this.servers = await api.serversStatus().catch(() => this.servers);
  }

  openServers(kind?: ServerKind) {
    if (kind) this.serverFocus = kind;
    this.refreshServers();
    this.showServers = true;
  }

  async toggleServer(kind: ServerKind) {
    const s = this.servers.find((x) => x.config.kind === kind);
    try {
      if (s?.running) await api.serverStop(kind);
      else await api.serverStart(kind);
    } catch (e) {
      this.alert(asApiError(e).message);
    }
    await this.refreshServers();
  }

  // ------------------------------------------------------------ tunnels (manager)
  async refreshTunnels() {
    this.tunnels = await api.tunnelsList().catch(() => []);
  }

  async saveTunnel(t: Tunnel) {
    try {
      await api.tunnelSave(t);
      await this.refreshTunnels();
    } catch (e) {
      this.alert(asApiError(e).message);
    }
  }

  async deleteTunnel(t: Tunnel) {
    if (!(await this.confirm(tr("Supprimer le tunnel « {name} » ?", { name: t.name })))) return;
    await api.tunnelDelete(t.id).catch((e) => this.alert(asApiError(e).message));
    await this.refreshTunnels();
  }

  async startTunnel(t: Tunnel, quiet = false) {
    const s = this.store.sessions.find((x) => x.id === t.session_id);
    if (!s) {
      if (!quiet) this.alert(tr("Le tunnel « {name} » utilise une session SSH qui n'existe plus.", { name: t.name }));
      return;
    }
    try {
      await this.withSecrets(s, (sec) => api.tunnelStart({ id: t.id, ...sec }));
    } catch (e) {
      const err = asApiError(e);
      if (err.kind !== "cancelled") this.alert(tr("Tunnel « {name} » : {msg}", { name: t.name, msg: err.message }));
    }
    await this.refreshTunnels();
  }

  async stopTunnel(t: Tunnel) {
    await api.tunnelStop(t.id).catch(() => {});
    await this.refreshTunnels();
  }

  /**
   * Runs `run` and, when the backend needs a secret (password, key passphrase,
   * jump host password), asks for it and tries again.
   */
  async withSecrets<T>(s: Session, run: (sec: Secrets) => Promise<T>, sec: Secrets = {}, note = ""): Promise<T> {
    try {
      return await run(sec);
    } catch (e) {
      const err = asApiError(e);
      const who = `${s.username ? s.username + "@" : ""}${s.host}`;
      // offered for every saved session, ticked when it already remembers its password
      // (sessions imported from another computer arrive with it off)
      const canStore = !!s.id && s.remember_password;
      const cancelled = { kind: "cancelled", message: tr("Connexion annulée.") };
      const check = s.id ? tr("Mémoriser dans le trousseau du système") : undefined;
      switch (err.kind) {
        case "need_password": {
          const r = await this.ask(note + tr("Mot de passe pour {who}", { who }), "", true, check, canStore);
          if (!r) throw cancelled;
          if (r.checked) await this.rememberPasswords(s);
          return this.withSecrets(s, run, { ...sec, password: r.value, remember: r.checked });
        }
        case "need_jump_password": {
          const rdgw = s.kind === "rdp" && !!s.extra?.rdp_gateway;
          const hop = err.hop ?? 0;
          const hops = jumpHops(s);
          const ju = s.extra?.rdp_gateway_user;
          const what = rdgw
            ? tr("Mot de passe de la passerelle RD {gw}", { gw: `${ju ? ju + "@" : ""}${s.extra?.rdp_gateway}` })
            : hops.length > 1
              ? tr("Mot de passe du rebond SSH n° {n} sur {total} ({host})", { n: hop + 1, total: hops.length, host: hops[hop] ? hopLabel(hops[hop]) : "?" })
              : tr("Mot de passe du rebond SSH {host}", { host: hops[0] ? hopLabel(hops[0]) : (s.extra?.jump_host ?? "") });
          const r = await this.ask(note + what, "", true, check, canStore);
          if (!r) throw cancelled;
          if (r.checked) await this.rememberPasswords(s);
          const next = hop === 0 ? { ...sec, jump_password: r.value } : { ...sec, hop_passwords: { ...sec.hop_passwords, [hop]: r.value } };
          return this.withSecrets(s, run, { ...next, remember: r.checked });
        }
        case "need_passphrase": {
          const r = await this.ask(note + tr("Passphrase de la clé {path}", { path: s.key_path }), "", true);
          if (!r) throw cancelled;
          return this.withSecrets(s, run, { ...sec, passphrase: r.value });
        }
        case "auth_failed":
          if (sec.password !== undefined) return this.withSecrets(s, run, { ...sec, password: undefined }, tr("⚠ Mot de passe refusé — "));
          if (sec.passphrase !== undefined) return this.withSecrets(s, run, { ...sec, passphrase: undefined }, tr("⚠ Clé refusée — "));
          break;
        case "jump_auth_failed": {
          const hop = err.hop ?? 0;
          if (hop === 0 && sec.jump_password !== undefined)
            return this.withSecrets(s, run, { ...sec, jump_password: undefined }, s.kind === "rdp" ? tr("⚠ Mot de passe de la passerelle refusé — ") : tr("⚠ Mot de passe du rebond refusé — "));
          if (hop > 0 && sec.hop_passwords?.[hop] !== undefined) {
            const { [hop]: _refused, ...rest } = sec.hop_passwords;
            return this.withSecrets(s, run, { ...sec, hop_passwords: rest }, tr("⚠ Mot de passe du rebond n° {n} refusé — ", { n: hop + 1 }));
          }
          break;
        }
        case "ssh":
          if (sec.passphrase !== undefined && /decrypt|passphrase|crypto/i.test(err.message))
            return this.withSecrets(s, run, { ...sec, passphrase: undefined }, tr("⚠ Passphrase incorrecte — "));
          break;
      }
      throw err;
    }
  }

  /** Turns on "remember the password" for a saved session (ticked in the password prompt). */
  async rememberPasswords(s: Session) {
    if (!s.id || s.remember_password) return;
    s.remember_password = true;
    const stored = this.store.sessions.find((x) => x.id === s.id);
    if (!stored) return;
    try {
      await api.sessionSave({ ...$state.snapshot(stored), remember_password: true } as Session);
      await this.reload();
    } catch (e) {
      this.alert(asApiError(e).message);
    }
  }

  /** A new session pre-filled with the global settings. */
  blank(folder = "", kind = "ssh"): Session {
    const s = newSession(folder, kind);
    const p = this.prefs;
    s.terminal = { font_family: p.termFont, font_size: p.termFontSize, theme: p.termTheme, scrollback: p.termScrollback };
    if (kind === "ssh") {
      s.sftp_enabled = p.sshSftp;
      if (p.sshX11) s.extra.x11 = "1";
      if (p.sshCompression) s.extra.compression = "1";
    }
    return s;
  }

  newSession(folder = "", kind = "ssh") {
    this.editing = this.blank(folder, kind);
  }

  // ------------------------------------------------------------ import
  async importFrom(source: string, path?: string) {
    const rep = await api.importRun(source, path);
    await this.reload();
    return rep;
  }

  // ------------------------------------------------------------ split screen / MultiExec
  setSplit(mode: SplitMode) {
    if (this.multiExec && mode !== "all") this.multiExec = false;
    this.split = mode;
    this.syncPanes();
  }

  /** Keeps `panes` consistent with the open tabs and the active tab. */
  syncPanes() {
    const keys = this.tabs.map((t) => t.key);
    let p = this.panes.filter((k) => keys.includes(k));
    if (this.split === "all") p = keys;
    else {
      const n = SPLIT_SLOTS[this.split];
      const a = this.activeKey;
      if (a !== HOME && keys.includes(a)) {
        const i = p.indexOf(a);
        if (i >= 0) this.lastPane = i;
        else if (p.length < n) {
          p.push(a);
          this.lastPane = p.length - 1;
        } else p[Math.min(this.lastPane, n - 1)] = a;
      }
      for (const k of keys) {
        if (p.length >= n) break;
        if (!p.includes(k)) p.push(k);
      }
      p = p.slice(0, n);
    }
    if (p.join() !== this.panes.join()) this.panes = p;
  }

  /** Number of pane slots of the current layout (0 = single). */
  get slots() {
    return this.split === "single" ? 0 : this.split === "all" ? this.panes.length : SPLIT_SLOTS[this.split];
  }

  toggleMultiExec() {
    if (this.multiExec) {
      this.multiExec = false;
      this.setSplit(this.splitBeforeMe);
    } else {
      this.splitBeforeMe = this.split;
      this.meExcluded = [];
      this.split = "all";
      this.multiExec = true;
      this.syncPanes();
      if (this.activeKey === HOME && this.tabs.length) this.activeKey = this.tabs[0].key;
    }
  }

  meIncluded(key: string) {
    return !this.meExcluded.includes(key);
  }

  meToggle(key: string) {
    this.meExcluded = this.meIncluded(key) ? [...this.meExcluded, key] : this.meExcluded.filter((k) => k !== key);
  }

  /** Terminals that receive MultiExec input / macros. */
  targets(): Tab[] {
    const live = this.tabs.filter((t) => t.state === "open" && t.connId && viewOf(t.session) === "terminal");
    if (this.multiExec) return live.filter((t) => this.meIncluded(t.key));
    return live.filter((t) => t.key === this.activeKey);
  }

  /** Called with every chunk typed in a terminal (the terminal already sent it to its own connection). */
  onInput(tabKey: string, data: string) {
    const r = this.recording;
    if (r && r.tabKey === tabKey) {
      const now = Date.now();
      r.steps.push({ data, delay_ms: r.steps.length ? now - r.last : 0 });
      r.last = now;
    }
    if (this.multiExec && this.meIncluded(tabKey)) {
      for (const t of this.targets()) if (t.key !== tabKey) api.termWrite(t.connId!, data).catch(() => {});
    }
  }

  // ------------------------------------------------------------ macros
  startRecording() {
    if (!this.active || this.active.state !== "open") return this.alert(tr("Ouvre et sélectionne d'abord un terminal connecté."));
    this.recording = { tabKey: this.active.key, steps: [], last: Date.now() };
  }

  async stopRecording() {
    const r = this.recording;
    this.recording = null;
    if (!r) return;
    if (!r.steps.length) return this.info(tr("Aucune frappe n'a été enregistrée."));
    const name = await this.askText(tr("Nom de la macro"), `Macro ${this.store.macros.length + 1}`);
    if (!name) return;
    await api.macroSave({ id: "", name, steps: $state.snapshot(r.steps) as MacroStep[] });
    await this.reload();
    this.sideTab = "macros";
    this.prefs.sidebar = true;
  }

  async playMacro(m: Macro) {
    const targets = this.targets();
    if (!targets.length) return this.alert(tr("Aucun terminal connecté pour rejouer la macro."));
    this.playing = true;
    try {
      for (const st of m.steps) {
        if (st.delay_ms) await sleep(Math.min(st.delay_ms, 1500));
        for (const t of targets) await api.termWrite(t.connId!, st.data).catch(() => {});
      }
    } finally {
      this.playing = false;
    }
    terminals.get(this.activeKey)?.focus();
  }

  async renameMacro(m: Macro) {
    const name = await this.askText(tr("Renommer la macro"), m.name);
    if (!name) return;
    await api.macroSave({ ...($state.snapshot(m) as Macro), name });
    await this.reload();
  }

  async deleteMacro(m: Macro) {
    if (!(await this.confirm(tr("Supprimer la macro « {name} » ?", { name: m.name })))) return;
    await api.macroDelete(m.id);
    await this.reload();
  }

  async saveSession(s: Session, openAfter = false) {
    this.editing = null;
    // a host of ~/.ssh/config cannot change: what was changed becomes a session of its own
    const linked = isLinked(s.id);
    if (linked) s = { ...s, id: "", folder: "" };
    try {
      const saved = await api.sessionSave(s);
      await this.reload();
      if (linked) this.info(tr("Copie « {name} » enregistrée dans vos sessions : l'hôte d'origine reste lu dans ~/.ssh/config.", { name: saved.name }));
      if (openAfter) this.openSession(saved);
    } catch (e) {
      this.alert(asApiError(e).message);
    }
  }

  async duplicate(s: Session) {
    const copy = structuredClone($state.snapshot(s)) as Session;
    copy.id = "";
    copy.name = `${s.name} (copie)`;
    if (isLinked(copy.folder)) copy.folder = "";
    await this.saveSession(copy);
  }

  async deleteSession(s: Session) {
    if (isLinked(s.id)) return this.info(tr("« {name} » vient de ~/.ssh/config : supprimez-le dans ce fichier.", { name: s.name }));
    if (!(await this.confirm(tr("Supprimer la session « {name} » ?", { name: s.name })))) return;
    await api.sessionDelete(s.id);
    this.recent = this.recent.filter((r) => r.session.id !== s.id);
    this.persistRecent();
    await this.reload();
  }

  async newFolder(parent: string) {
    const name = await this.askText(tr("Nom du dossier"), "");
    if (!name) return;
    await api.folderSave({ id: "", name, parent });
    await this.reload();
  }

  async renameFolder(f: Folder) {
    const name = await this.askText(tr("Renommer le dossier"), f.name);
    if (!name) return;
    await api.folderSave({ ...f, name });
    await this.reload();
  }

  async deleteFolder(f: Folder) {
    if (!(await this.confirm(tr("Supprimer le dossier « {name} », ses sous-dossiers et toutes leurs sessions ?", { name: f.name }))))
      return;
    await api.folderDelete(f.id);
    await this.reload();
  }

  private persistRecent() {
    try {
      localStorage.setItem(RECENT_KEY, JSON.stringify($state.snapshot(this.recent)));
    } catch {
      /* ignore */
    }
  }

  private remember(s: Session) {
    const key = (x: Session) => (x.id ? x.id : `${x.kind}|${x.username}|${x.host}|${x.port}|${JSON.stringify(x.extra)}`);
    const k = key(s);
    this.recent = [{ session: structuredClone($state.snapshot(s)) as Session, at: Date.now() }, ...this.recent.filter((r) => key(r.session) !== k)].slice(0, 15);
    this.persistRecent();
  }

  // ------------------------------------------------------------ tabs / connections
  openSession(s: Session, secrets?: Secrets) {
    const p = protocol(s.kind);
    if (!p.ready) {
      this.info(tr("Le type de session « {name} » arrive dans une prochaine étape.", { name: p.label }));
      return;
    }
    const session = structuredClone($state.snapshot(s)) as Session;
    if (!session.name) session.name = describe(session);
    const tab: Tab = {
      key: crypto.randomUUID(),
      session,
      title: session.name,
      connId: null,
      status: "",
      state: "connecting",
    };
    this.tabs.push(tab);
    this.activeKey = tab.key;
    if (secrets) this.pendingSecrets.set(tab.key, secrets);
    this.remember(session);
    this.connect(this.tabs[this.tabs.length - 1]);
  }

  /**
   * Opens a text file in an editor tab: local when `connId` is empty, else a remote file
   * of that SSH / SFTP / FTP connection (`source` names it, e.g. "user@host").
   * An empty path opens a new, unnamed file.
   */
  openEditor(path: string, connId = "", source = "") {
    const open = this.tabs.find(
      (t) => path && t.session.kind === "editor" && t.session.extra?.path === path && (t.session.extra?.conn ?? "") === connId,
    );
    if (open) {
      this.activeKey = open.key;
      return;
    }
    const s = this.blank("", "editor");
    s.extra = { path, conn: connId, source };
    s.name = path ? path.split(/[\\/]/).pop() || path : tr("Nouveau fichier");
    const tab: Tab = { key: crypto.randomUUID(), session: s, title: s.name, connId: null, status: "", state: "open" };
    this.tabs.push(tab);
    this.activeKey = tab.key;
  }

  /** Opens a comparison tab (two files or two folders; empty paths: chosen in the tab). */
  openDiff(left = "", right = "", mode: "files" | "dirs" = "files") {
    const s = this.blank("", "diff");
    s.extra = { left, right, mode };
    s.name = tr("Comparaison");
    const tab: Tab = { key: crypto.randomUUID(), session: s, title: s.name, connId: null, status: "", state: "open" };
    this.tabs.push(tab);
    this.activeKey = tab.key;
  }

  /** Opens a local terminal with the given shell id (default shell when empty). */
  startLocalTerminal(shellId = "") {
    const sh = this.shells.find((x) => x.id === (shellId || this.prefs.defaultShell)) ?? this.shells[0];
    const s = this.blank("", "shell");
    if (sh?.id.startsWith("wsl:")) {
      s.kind = "wsl";
      s.extra = { distro: sh.id.slice(4) };
    } else {
      s.extra = { shell: sh?.id ?? "" };
    }
    s.name = sh?.label ?? tr("Terminal local");
    this.openSession(s);
  }

  /**
   * Quick connect, like a command line: `user@host`, `host:port`,
   * `ssh user@host -p 2222`, `telnet host 23`, `rlogin user@host`,
   * `mosh user@host`, `serial COM3 9600`, `wsl Ubuntu`, `cmd`, `powershell`.
   */
  quickConnect(text: string) {
    const parts = text.trim().split(/\s+/).filter(Boolean);
    if (!parts.length) return;
    const known = ["ssh", "telnet", "rlogin", "mosh", "serial", "wsl"];
    let kind = "ssh";
    if (known.includes(parts[0].toLowerCase())) kind = parts.shift()!.toLowerCase();
    else {
      const sh = this.shells.find((x) => x.id === parts[0].toLowerCase());
      if (sh && parts.length === 1) return this.startLocalTerminal(sh.id);
    }
    const s = this.blank("", kind);
    if (kind === "serial") {
      s.extra = { serial_port: parts[0] ?? "", baud: parts[1] ?? "115200" };
    } else if (kind === "wsl") {
      s.extra = { distro: parts[0] ?? "" };
    } else {
      let target = parts.shift() ?? "";
      for (let i = 0; i < parts.length; i++) {
        if (parts[i] === "-p" && parts[i + 1]) s.port = Number(parts[++i]) || s.port;
        else if (parts[i] === "-l" && parts[i + 1]) s.username = parts[++i];
        else if (/^\d+$/.test(parts[i])) s.port = Number(parts[i]);
      }
      const at = target.lastIndexOf("@");
      if (at > 0) {
        s.username = target.slice(0, at);
        target = target.slice(at + 1);
      }
      const m = /^\[(.+)\]:(\d+)$/.exec(target) ?? /^([^:]+):(\d+)$/.exec(target);
      if (m) {
        target = m[1];
        s.port = Number(m[2]);
      }
      s.host = target;
      if (!s.host) return;
    }
    s.remember_password = false;
    this.openSession(s);
  }

  async connect(tab: Tab, initialSecrets?: Secrets): Promise<ApiError | null> {
    const s = tab.session;
    tab.state = "connecting";
    if (s.kind === "browser" || s.kind === "editor" || s.kind === "diff") {
      // no backend connection: the view owns its content
      tab.state = "open";
      tab.status = "";
      return null;
    }
    tab.status = protocol(s.kind).remote ? tr("Connexion à {target}…", { target: describe(s) }) : tr("Démarrage : {target}…", { target: describe(s) });
    try {
      const snap = $state.snapshot(s) as Session;
      if (snap.kind === "rdp") {
        // "adapt to the window": size of the tab area, in physical pixels
        const r = document.querySelector(".terms")?.getBoundingClientRect();
        const k = window.devicePixelRatio || 1;
        // (the embedded viewer keeps a 28 px toolbar above the desktop)
        const bar = viewOf(snap) === "rdp" ? (snap.extra?.rdp_monitor === "0" ? 30 : 53) : 0;
        if (r) snap.extra = { ...snap.extra, rdp_w: String(Math.round(r.width * k)), rdp_h: String(Math.round((r.height - bar) * k)) };
      }
      if (this.prefs.termLog) snap.extra = { ...snap.extra, log_dir: this.prefs.termLogDir };
      if (this.prefs.termFetch && ["ssh", "shell", "wsl"].includes(snap.kind)) snap.extra = { ...snap.extra, fetch: "1" };
      if (snap.kind === "ssh" || snap.kind === "sftp") {
        snap.extra = { ...snap.extra, ssh_agent: this.prefs.sshAgent ? "1" : "", agent_forward: this.prefs.agentForward ? "1" : "" };
      }
      if (snap.kind === "ssh") {
        snap.extra = { ...snap.extra, keepalive: String(this.prefs.keepalive), banner: this.prefs.sshBanner ? "1" : "" };
        // like the original: the X server is started on demand for X11 sessions
        const x = this.xserver;
        if (snap.extra.x11 === "1" && this.prefs.xAutoStart && x && !x.running && x.kind && x.kind !== "native")
          this.xserver = await api.xserverStart().catch(() => x);
      }
      // size is corrected by the terminal right after attaching
      const initial = initialSecrets ?? this.pendingSecrets.get(tab.key) ?? {};
      this.pendingSecrets.delete(tab.key);
      const connId = await this.withSecrets(
        s,
        async (sec) => {
          const scale = Math.round((window.devicePixelRatio || 1) * 100);
          const id = await api.termOpen({ session: { ...snap, remember_password: s.remember_password }, cols: guessCols(snap), rows: 32, scale, ...sec });
          // kept in memory only, to open a separate SFTP session later
          if (sec.password !== undefined || sec.jump_password !== undefined || sec.hop_passwords) this.typedSecrets.set(tab.key, { ...sec });
          return id;
        },
        initial,
      );
      tab.connId = connId;
      tab.state = "open";
      tab.status = "";
      tab.openedAt = Date.now();
      if (s.kind === "ssh" && s.sftp_enabled && tab.key === this.activeKey && this.prefs.sidebar) this.sideTab = "sftp";
      // macro launched at startup (session "bookmark" settings), once the shell has shown its prompt
      const startup = this.store.macros.find((m) => m.id === s.extra?.startup_macro);
      if (startup && viewOf(s) === "terminal") {
        void (async () => {
          await sleep(1200);
          for (const st of startup.steps) {
            if (tab.connId !== connId) return; // closed or reconnected meanwhile
            if (st.delay_ms) await sleep(Math.min(st.delay_ms, 1500));
            await api.termWrite(connId, st.data).catch(() => {});
          }
        })();
      }
      return null;
    } catch (e) {
      const err = asApiError(e);
      tab.state = "error";
      tab.status = err.kind === "cancelled" ? err.message : tr("Échec : {msg}", { msg: err.message });
      return err;
    }
  }

  // ------------------------------------------------------------ automatic reconnection
  private retryTimers = new Map<string, ReturnType<typeof setTimeout>>();

  /** Whether the tab reconnects by itself after a lost connection (RDP: on unless disabled; SSH: when enabled). */
  autoReconnects(t: Tab): boolean {
    const v = t.session.extra?.reconnect;
    if (t.session.kind === "rdp") return v !== "0" && viewOf(t.session) === "rdp";
    if (t.session.kind === "ssh") return v === "1";
    return false;
  }

  /** Plans the next attempt (2 s, 5 s, 15 s, 30 s, then every minute). */
  private scheduleRetry(t: Tab, reason: string) {
    const attempt = (t.retry?.attempt ?? 0) + 1;
    const delay = RETRY_DELAYS[Math.min(attempt - 1, RETRY_DELAYS.length - 1)];
    t.retry = { attempt, at: Date.now() + delay * 1000, reason };
    clearTimeout(this.retryTimers.get(t.key));
    this.retryTimers.set(t.key, setTimeout(() => this.retryNow(t), delay * 1000));
  }

  /** Attempts the reconnection now (keeps the view, so a full-screen desktop stays full screen). */
  async retryNow(t: Tab) {
    clearTimeout(this.retryTimers.get(t.key));
    this.retryTimers.delete(t.key);
    if (!t.retry || !this.tabs.includes(t) || t.retry.at === 0) return;
    t.retry = { ...t.retry, at: 0 };
    const old = t.connId;
    if (old) api.termClose(old).catch(() => {});
    // password typed earlier in this tab (memory only), else the keyring, else asked again
    const typed = this.typedSecrets.get(t.key);
    const err = await this.connect(t, typed ? { ...typed } : undefined);
    if (!t.retry) {
      // cancelled meanwhile: drop the new connection
      return;
    }
    if (!err) {
      t.retry = undefined;
      return;
    }
    // network failures retry again; a refused password, a cancelled prompt… stop here
    if (["conn", "timeout", "io", "ssh"].includes(err.kind)) this.scheduleRetry(t, err.message);
    else t.retry = undefined;
  }

  cancelRetry(t: Tab) {
    clearTimeout(this.retryTimers.get(t.key));
    this.retryTimers.delete(t.key);
    t.retry = undefined;
    if (t.state === "connecting") t.state = "closed";
  }

  /**
   * The computer woke up (or the network came back): planned reconnections go now, and open
   * desktops check their connection (event `orbiterm-probe`, see RdpView). A dead connection
   * fails on that write and reconnects as a lost one; a live one is left alone. `slept` is only
   * a guess (a gap in the page's clock): Windows and WebView2 also slow a hidden window's
   * timers down to once a minute, and reconnecting then cut the session every minute.
   */
  onWake(slept: boolean) {
    for (const t of this.tabs) if (t.retry?.at) this.retryNow(t);
    if (slept) window.dispatchEvent(new Event("orbiterm-probe"));
  }

  reconnect(tab: Tab) {
    this.cancelRetry(tab);
    const old = tab.connId;
    tab.connId = null;
    if (old) api.termClose(old).catch(() => {});
    this.connect(tab);
  }

  async closeTab(tab: Tab) {
    if (tab.dirty && !(await this.confirm(tr("« {name} » a des modifications non enregistrées. Fermer quand même ?", { name: tab.title })))) return;
    this.typedSecrets.delete(tab.key);
    this.cancelRetry(tab);
    if (tab.connId) await api.termClose(tab.connId).catch(() => {});
    if (tab.session.kind === "browser") await api.browserClose(`browser-${tab.key}`).catch(() => {});
    const i = this.tabs.findIndex((t) => t.key === tab.key);
    if (i < 0) return;
    this.tabs.splice(i, 1);
    if (this.activeKey === tab.key) this.activeKey = this.tabs[Math.min(i, this.tabs.length - 1)]?.key ?? HOME;
  }

  async closeAllTabs() {
    for (const t of [...this.tabs]) await this.closeTab(t);
  }

  duplicateTab(tab: Tab) {
    this.openSession(tab.session);
  }

  /**
   * From an SSH tab: creates (or reuses) a saved SFTP session to the same
   * server, with the same login, key and jump host, and opens it. The
   * password is saved in the system keyring for the new session.
   */
  async openSeparateSftp(tab: Tab) {
    const src = $state.snapshot(tab.session) as Session;
    if (src.kind !== "ssh" && src.kind !== "sftp") return;
    const same = (x: Session) =>
      x.kind === "sftp" &&
      x.host.toLowerCase() === src.host.toLowerCase() &&
      x.port === src.port &&
      x.username === src.username &&
      (x.extra?.jump_host ?? "") === (src.extra?.jump_host ?? "");
    let target = this.store.sessions.find(same);
    if (!target) {
      const s = this.blank(src.folder, "sftp");
      const who = `${src.username ? src.username + "@" : ""}${src.host}`;
      s.name = `${src.id && src.name ? src.name : who} (SFTP)`;
      s.host = src.host;
      s.port = src.port;
      s.username = src.username;
      s.auth = src.auth;
      s.key_path = src.key_path;
      s.remember_password = true;
      for (const k of ["jump_host", "jump_port", "jump_user", "jump_key", "compression"])
        if (src.extra?.[k]) s.extra[k] = src.extra[k];
      target = await api.sessionSave(s);
      await this.reload();
    } else if (!target.remember_password) {
      target = await api.sessionSave({ ...$state.snapshot(target), remember_password: true } as Session);
      await this.reload();
    }
    // password: typed in this tab (memory), else copied inside the keyring
    const typed = this.typedSecrets.get(tab.key);
    let secrets: Secrets | undefined;
    if (typed && (typed.password !== undefined || typed.jump_password !== undefined || typed.hop_passwords)) {
      secrets = { password: typed.password, jump_password: typed.jump_password, hop_passwords: typed.hop_passwords, remember: true };
    } else if (src.id) {
      await api.passwordCopy(src.id, target.id).catch(() => false);
    }
    this.openSession(target, secrets);
  }

  async renameTab(tab: Tab) {
    const name = await this.askText(tr("Renommer l'onglet"), tab.title);
    if (name) tab.title = name;
  }

  nextTab(dir: 1 | -1) {
    const keys = [HOME, ...this.tabs.map((t) => t.key)];
    const i = keys.indexOf(this.activeKey);
    this.activeKey = keys[(i + dir + keys.length) % keys.length];
  }

  onConnectionClosed(connId: string, reason = "", ended = false, lost = false) {
    const t = this.tabs.find((x) => x.connId === connId);
    if (t && lost && !t.retry && t.openedAt !== undefined && this.autoReconnects(t)) {
      // lost link (sleep, Wi-Fi): the server keeps the session, reconnect by itself
      t.status = reason;
      t.state = "closed";
      api.termClose(connId).catch(() => {});
      this.scheduleRetry(t, reason);
      return;
    }
    if (t && ended && this.closesOnEnd(t)) {
      // the user quit the session (exit, logoff): no dead screen, back to the home tab
      const wasActive = this.activeKey === t.key;
      t.state = "closed";
      this.closeTab(t).then(() => {
        if (wasActive) this.activeKey = HOME;
      });
      return;
    }
    if (t) {
      // views without a terminal (RDP, VNC…) show it from tab.status
      t.status = reason;
      // the terminal prints the reason; release the backend connection
      t.state = "closed";
      api.termClose(connId).catch(() => {});
    }
  }

  /** Whether a tab whose session was quit normally closes by itself. */
  private closesOnEnd(t: Tab): boolean {
    if (!this.prefs.closeOnEnd || t.dirty) return false;
    // a session that ends right away (failing command, remote command printing a result)
    // keeps its tab so its output can be read
    if (t.openedAt === undefined || Date.now() - t.openedAt < 3000) return false;
    if ((t.session.extra?.command ?? "").trim() !== "") return false;
    return true;
  }

  async answerAuth(ok: boolean) {
    const a = this.authAsks.shift();
    if (a) await api.authAnswer(a.request_id, ok ? [...a.answers] : null);
  }

  async answerHostKey(accept: boolean) {
    const hk = this.hostKeys.shift();
    if (hk) await api.hostkeyAnswer(hk.request_id, accept);
  }
}

export const app = new App();
