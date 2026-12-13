// Interface preferences (saved in localStorage), interface themes and split-screen layouts.
import type { CustomTheme } from "./termthemes";
import { tr, type LangPref } from "./i18n.svelte";
import type { KeyMap } from "./shortcuts";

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

export const PREFS_KEY = "orbiterm.prefs";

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
export const SPLIT_SLOTS: Record<SplitMode, number> = { single: 1, v2: 2, h2: 2, grid4: 4, all: 0 };

export function loadJson<T>(key: string, fallback: T): T {
  try {
    const v = localStorage.getItem(key);
    return v ? { ...fallback, ...JSON.parse(v) } : fallback;
  } catch {
    return fallback;
  }
}

/** Prefs saved by older versions: adopt the new palette once. */
export function migratePrefs(p: Prefs): Prefs {
  try {
    const raw = JSON.parse(localStorage.getItem(PREFS_KEY) ?? "{}");
    if (raw && !("uiTheme" in raw) && p.termTheme === "dark") p.termTheme = "orbiterm";
  } catch {
    /* ignore */
  }
  return p;
}

