// The interface themes: a palette (data-skin, data-theme) in a form (classic or modern, data-form).
import { tr } from "./i18n.svelte";

const IDS = ["system", "light", "dark", "graphite", "graphite-light", "cyber", "ascii", "sorciere"] as const;
type Classic = (typeof IDS)[number];
/** "modern", "modern-light" and "modern-dark" are the violet palette, which has no classic form. */
export type UiTheme = Classic | `modern-of-${Classic}` | "modern" | "modern-light" | "modern-dark";

export interface ThemeDef {
  id: UiTheme;
  label: string;
  modern: boolean;
  /** data-skin; "" for cream and brown, the default palette */
  skin: string;
  /** null: follows the system */
  dark: boolean | null;
}

const NAMES: Record<Classic, () => string> = {
  system: () => tr("Crème / brun (système)"),
  light: () => tr("Crème"),
  dark: () => tr("Brun"),
  graphite: () => tr("Gris sombre"),
  "graphite-light": () => tr("Gris clair"),
  cyber: () => "Cyberpunk",
  ascii: () => "ASCII",
  sorciere: () => tr("Sorcière verte (inspiré de C.C.)"),
};
const def = (id: UiTheme, label: () => string, modern: boolean, skin: string, dark: boolean | null): ThemeDef => ({ id, get label() { return label(); }, modern, skin, dark });
const family = (modern: boolean) =>
  IDS.map((c) => def(modern ? `modern-of-${c}` : c, NAMES[c], modern, ["system", "light", "dark"].includes(c) ? "" : c, c === "system" ? null : !["light", "graphite-light"].includes(c)));

export const UI_THEMES: ThemeDef[] = [
  def("modern", () => tr("Violet (système)"), true, "violet", null),
  def("modern-light", () => tr("Violet clair"), true, "violet", false),
  def("modern-dark", () => tr("Violet sombre"), true, "violet", true),
  ...family(true),
  ...family(false),
];

/** Colour theme of the terminals that goes with an interface palette. */
export function terminalOf(t: ThemeDef, dark: boolean): string {
  if (t.skin === "") return dark ? "brun" : "creme";
  if (t.skin === "violet") return dark ? "violet" : "violet-light";
  return t.skin;
}

/** An unknown name (older or newer version, edited file) gives the default theme. */
export const themeOf = (id: string): ThemeDef => UI_THEMES.find((t) => t.id === id) ?? UI_THEMES.find((t) => t.id === "system")!;

/** Dark to light and back ("Mode sombre"): same form, and same palette when it has both tones. */
export function otherTone(id: string, darkNow: boolean): UiTheme {
  const t = themeOf(id);
  const pair: Record<string, string> = { graphite: "graphite-light", "graphite-light": "graphite" };
  const find = (skin: string) => UI_THEMES.find((x) => x.modern === t.modern && x.skin === skin && x.dark === !darkNow);
  return (find(pair[t.skin] ?? t.skin) ?? find(""))!.id;
}

/** The same palette in the other form; violet, which has only one, gives cream / brown. */
export function otherForm(id: string): UiTheme {
  const t = themeOf(id);
  if (!t.modern) return `modern-of-${t.id as Classic}`;
  if (t.skin === "violet") return t.dark === null ? "system" : t.dark ? "dark" : "light";
  return t.id.slice("modern-of-".length) as Classic;
}
