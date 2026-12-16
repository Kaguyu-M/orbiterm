import { tr, tk } from "./i18n.svelte";
import { theme } from "./theme.svelte";
// Colour themes of the terminals: the built-in ones and the user's own (made in the theme
// editor of the settings, saved with the preferences).

export type ThemeColors = Record<string, string>;

export interface CustomTheme {
  /** "custom:<random>" */
  id: string;
  name: string;
  colors: ThemeColors;
}

/** Keys of an xterm.js theme the editor shows, with their labels (French text, translated with tr). */
export const BASE_KEYS: Array<[string, string]> = [
  ["background", tk("Fond")],
  ["foreground", tk("Texte")],
  ["cursor", tk("Curseur")],
  ["cursorAccent", tk("Texte sous le curseur")],
  ["selectionBackground", tk("Sélection")],
  ["selectionForeground", tk("Texte sélectionné")],
];
export const ANSI_KEYS: Array<[string, string]> = [
  ["black", tk("Noir")],
  ["red", tk("Rouge")],
  ["green", tk("Vert")],
  ["yellow", tk("Jaune")],
  ["blue", tk("Bleu")],
  ["magenta", tk("Magenta")],
  ["cyan", tk("Cyan")],
  ["white", tk("Blanc")],
  ["brightBlack", tk("Noir vif")],
  ["brightRed", tk("Rouge vif")],
  ["brightGreen", tk("Vert vif")],
  ["brightYellow", tk("Jaune vif")],
  ["brightBlue", tk("Bleu vif")],
  ["brightMagenta", tk("Magenta vif")],
  ["brightCyan", tk("Cyan vif")],
  ["brightWhite", tk("Blanc vif")],
];

/** xterm.js defaults, for the colours a built-in theme leaves out. */
const XTERM_DEFAULTS: ThemeColors = {
  background: "#000000",
  foreground: "#ffffff",
  cursor: "#ffffff",
  cursorAccent: "#000000",
  selectionBackground: "#4a5a78",
  black: "#2e3436",
  red: "#cc0000",
  green: "#4e9a06",
  yellow: "#c4a000",
  blue: "#3465a4",
  magenta: "#75507b",
  cyan: "#06989a",
  white: "#d3d7cf",
  brightBlack: "#555753",
  brightRed: "#ef2929",
  brightGreen: "#8ae234",
  brightYellow: "#fce94f",
  brightBlue: "#729fcf",
  brightMagenta: "#ad7fa8",
  brightCyan: "#34e2e2",
  brightWhite: "#eeeeec",
};

export const BUILTIN_THEMES: Record<string, ThemeColors> = {
  dark: { background: "#000000", foreground: "#e6e6e6", cursor: "#e6e6e6", selectionBackground: "#4a5a78" },
  light: { background: "#ffffff", foreground: "#1d2027", cursor: "#1d2027", selectionBackground: "#b5d0f5",
    black: "#1d2027", brightBlack: "#5b6470", white: "#c9d1db", brightWhite: "#ffffff", yellow: "#a87b00", brightYellow: "#b88a00" },
  solarized: { background: "#002b36", foreground: "#93a1a1", cursor: "#93a1a1", selectionBackground: "#2a4a55" },
  // palette Orbiterm : brun profond / crème / ambre / olive
  brun: { background: "#28251f", foreground: "#f3ede0", cursor: "#d9a35f", cursorAccent: "#28251f", selectionBackground: "#58402b",
    black: "#28251f", red: "#c0583f", green: "#8f9a5c", yellow: "#d9a35f", blue: "#7f95a8", magenta: "#b0806a", cyan: "#8fae9c", white: "#d8cfbd",
    brightBlack: "#62553b", brightRed: "#e07a5f", brightGreen: "#b5c07a", brightYellow: "#f0c27e", brightBlue: "#a3b8c9", brightMagenta: "#d4a38b", brightCyan: "#b3d1bf", brightWhite: "#f3ede0" },
  creme: { background: "#f3ede0", foreground: "#28251f", cursor: "#9c6f3e", cursorAccent: "#f3ede0", selectionBackground: "#e0cfae",
    black: "#28251f", red: "#a8432f", green: "#5a6b2e", yellow: "#9c6f3e", blue: "#3f5d78", magenta: "#7e4a5a", cyan: "#3f7466", white: "#cfc5b0",
    brightBlack: "#62553b", brightRed: "#c0583f", brightGreen: "#696b4d", brightYellow: "#b9853f", brightBlue: "#557a9b", brightMagenta: "#9b6276", brightCyan: "#4f8f7e", brightWhite: "#ffffff" },
  // néon : nuit bleu-violet, cyan / magenta / jaune
  cyber: { background: "#05060f", foreground: "#c8f6ff", cursor: "#ff2a8a", cursorAccent: "#05060f", selectionBackground: "#3a1a6e",
    black: "#0d0e1f", red: "#ff3b6b", green: "#3dffa2", yellow: "#fcee0a", blue: "#3d8bff", magenta: "#ff2a8a", cyan: "#00e5ff", white: "#c8d3ff",
    brightBlack: "#5b6190", brightRed: "#ff6e93", brightGreen: "#7dffc2", brightYellow: "#fff566", brightBlue: "#7fb2ff", brightMagenta: "#ff6fb5", brightCyan: "#7df3ff", brightWhite: "#ffffff" },
  // gris classique
  graphite: { background: "#2b2b2b", foreground: "#dcdcdc", cursor: "#dcdcdc", cursorAccent: "#2b2b2b", selectionBackground: "#214283",
    black: "#1e1e1e", red: "#e0605a", green: "#7bb662", yellow: "#d9a441", blue: "#5c9ad6", magenta: "#b07cc6", cyan: "#56b6c2", white: "#c8c8c8",
    brightBlack: "#777b7e", brightRed: "#f0817b", brightGreen: "#9bd17f", brightYellow: "#ebc06b", brightBlue: "#8ab4e8", brightMagenta: "#cba0dd", brightCyan: "#7fd2dc", brightWhite: "#ffffff" },
  "graphite-light": { background: "#ffffff", foreground: "#1e1e1e", cursor: "#1e1e1e", cursorAccent: "#ffffff", selectionBackground: "#cce4f7",
    black: "#1e1e1e", red: "#c42b1c", green: "#2e7d32", yellow: "#8f6a00", blue: "#0067c0", magenta: "#8e3a9d", cyan: "#00798c", white: "#c8c8c8",
    brightBlack: "#6b6b6b", brightRed: "#d9534a", brightGreen: "#3f9443", brightYellow: "#a67c00", brightBlue: "#2f86d6", brightMagenta: "#a857b6", brightCyan: "#1a93a6", brightWhite: "#ffffff" },
  // Violet : la palette du style moderne (fond = celui des panneaux)
  violet: { background: "#1e1e26", foreground: "#e6e6ef", cursor: "#a58bff", cursorAccent: "#1e1e26", selectionBackground: "#453a73",
    black: "#2a2a34", red: "#ff7b87", green: "#6fcf9a", yellow: "#f5b64c", blue: "#7aa2f7", magenta: "#b79cff", cyan: "#6cc7d9", white: "#c9c9d6",
    brightBlack: "#74748a", brightRed: "#ff9aa3", brightGreen: "#93e0b5", brightYellow: "#ffcd7a", brightBlue: "#9dbcff", brightMagenta: "#cdb9ff", brightCyan: "#95dbe8", brightWhite: "#ffffff" },
  "violet-light": { background: "#ffffff", foreground: "#1f1f2b", cursor: "#6d42e0", cursorAccent: "#ffffff", selectionBackground: "#dcd3fb",
    black: "#1f1f2b", red: "#c22a3e", green: "#25784b", yellow: "#946000", blue: "#1d56c9", magenta: "#6d42e0", cyan: "#0b7285", white: "#c4c4d0",
    brightBlack: "#6b6b7d", brightRed: "#d9485a", brightGreen: "#2f8f5b", brightYellow: "#a87000", brightBlue: "#3b78e7", brightMagenta: "#8660ee", brightCyan: "#1a8a9e", brightWhite: "#ffffff" },
  // ASCII : terminal texte d'autrefois, noir et niveaux de gris (les couleurs restent distinctes
  // par leur luminosité), la sélection en vidéo inverse
  ascii: { background: "#000000", foreground: "#c8c8c8", cursor: "#f0f0f0", cursorAccent: "#000000", selectionBackground: "#c8c8c8", selectionForeground: "#000000",
    black: "#3a3a3a", red: "#9a9a9a", green: "#b4b4b4", yellow: "#d2d2d2", blue: "#7c7c7c", magenta: "#a6a6a6", cyan: "#bebebe", white: "#c8c8c8",
    brightBlack: "#5e5e5e", brightRed: "#d0d0d0", brightGreen: "#e2e2e2", brightYellow: "#ffffff", brightBlue: "#b0b0b0", brightMagenta: "#dadada", brightCyan: "#ececec", brightWhite: "#ffffff" },
  // Sorcière verte (inspiré de C.C.) : nuit violet-noir, vert tilleul des cheveux, or des yeux,
  // blanc de la camisole, rouge-magenta du sceau
  sorciere: { background: "#120d17", foreground: "#efe9e1", cursor: "#9fdc8a", cursorAccent: "#120d17", selectionBackground: "#3d2450",
    black: "#1c1524", red: "#e2416e", green: "#9fdc8a", yellow: "#e6b450", blue: "#7f8fe0", magenta: "#c062c9", cyan: "#76d4c4", white: "#d9d1c7",
    brightBlack: "#5f5170", brightRed: "#ff6f96", brightGreen: "#c4f0b0", brightYellow: "#f5cf7c", brightBlue: "#a9b5f5", brightMagenta: "#dc8ee3", brightCyan: "#a2ebdf", brightWhite: "#fbf8f3" },
};

/**
 * Follows the interface theme. The id is the one every session got by default while it only meant
 * the brown theme: the saved sessions follow without being rewritten, older versions still read them.
 */
export const AUTO_THEME = "orbiterm";
export const resolveTheme = (id: string): string => (id === AUTO_THEME ? theme.term : id);

export const BUILTIN_LABELS: Array<[string, string]> = [
  [AUTO_THEME, tk("Assorti au thème de l'interface")],
  ["dark", tk("Noir")],
  ["light", tk("Clair")],
  ["solarized", tk("Solarized")],
  ["brun", tk("Orbiterm brun")],
  ["creme", tk("Orbiterm crème")],
  ["cyber", tk("Cyberpunk néon")],
  ["graphite", tk("Gris sombre")],
  ["graphite-light", tk("Gris clair")],
  ["violet", tk("Violet sombre")],
  ["violet-light", tk("Violet clair")],
  ["ascii", tk("ASCII (texte noir et gris)")],
  ["sorciere", tk("Sorcière verte (inspiré de C.C.)")],
];

/** Colours of theme `id` (a custom theme unknown here falls back to "dark"). */
export function themeColors(id: string, custom: CustomTheme[] = []): ThemeColors {
  const c = custom.find((t) => t.id === id);
  if (c) return { ...c.colors };
  return { ...(BUILTIN_THEMES[resolveTheme(id)] ?? BUILTIN_THEMES.dark) };
}

/** Every colour of a theme, the ones it leaves out taken from xterm's defaults. */
export function fullColors(id: string, custom: CustomTheme[] = []): ThemeColors {
  return { ...XTERM_DEFAULTS, ...themeColors(id, custom) };
}

/** Options of a theme <select>: built-in themes, then the user's. */
export function themeChoices(custom: CustomTheme[] = []): Array<[string, string]> {
  return [...BUILTIN_LABELS.map(([id, l]): [string, string] => [id, tr(l)]), ...custom.map((t): [string, string] => [t.id, tr("{name} (personnalisé)", { name: t.name })])];
}

/** Relative luminance of a #rrggbb colour (0 = black, 1 = white). */
export function luminance(hex: string): number {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return 0;
  const n = parseInt(m[1], 16);
  const ch = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
}

/** Light background? (keyword colours of the terminal are darker then) */
export function isLight(id: string, custom: CustomTheme[] = []): boolean {
  return luminance(themeColors(id, custom).background ?? "#000000") > 0.5;
}

/** #rrggbb + opacity (0..1) → rgba(): background of a terminal drawn over an image. */
export function withAlpha(hex: string, alpha: number): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return hex;
  const n = parseInt(m[1], 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${Math.max(0, Math.min(1, alpha))})`;
}

/**
 * Colour scheme pasted by the user: Windows Terminal ("schemes" entry: background,
 * foreground, cursorColor, selectionBackground, black…brightWhite, "purple" for magenta) or
 * an xterm.js theme object. Returns the recognised colours, or null.
 */
export function parseScheme(text: string): { name: string; colors: ThemeColors } | null {
  let obj: unknown;
  try {
    obj = JSON.parse(text);
  } catch {
    return null;
  }
  if (obj && typeof obj === "object" && Array.isArray((obj as { schemes?: unknown }).schemes)) {
    obj = (obj as { schemes: unknown[] }).schemes[0];
  }
  if (!obj || typeof obj !== "object") return null;
  const src = obj as Record<string, unknown>;
  const alias: Record<string, string> = { cursorColor: "cursor", purple: "magenta", brightPurple: "brightMagenta" };
  const known = new Set([...BASE_KEYS, ...ANSI_KEYS].map(([k]) => k));
  const colors: ThemeColors = {};
  for (const [k, v] of Object.entries(src)) {
    const key = alias[k] ?? k;
    if (known.has(key) && typeof v === "string" && /^#[0-9a-f]{6}$/i.test(v.trim())) colors[key] = v.trim().toLowerCase();
  }
  if (!colors.background && !colors.foreground) return null;
  return { name: typeof src.name === "string" && src.name.trim() ? src.name.trim() : tr("Thème importé"), colors };
}
