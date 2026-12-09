// Interface language. The French text is the key: `tr("Fermer")` gives "Close" in English and the
// text itself in French (or when no translation exists yet). `scripts/i18n-check.mjs` checks that
// every key used in the code has its English entry in `i18n-en.ts`.
import { EN } from "./i18n-en";

export type Lang = "fr" | "en";
export type LangPref = "auto" | Lang;

export const i18n = $state({ lang: "fr" as Lang });

/** Language of the system (browser engine), French or English. */
export function systemLang(): Lang {
  const l = (typeof navigator !== "undefined" && (navigator.languages?.[0] || navigator.language)) || "fr";
  return l.toLowerCase().startsWith("fr") ? "fr" : "en";
}

export function resolveLang(pref: LangPref | undefined): Lang {
  return pref === "fr" || pref === "en" ? pref : systemLang();
}

/** Translate a French text into the interface language; `{name}` takes `vars.name`. */
export function tr(fr: string, vars?: Record<string, string | number>): string {
  let s = i18n.lang === "en" ? (EN[fr] ?? fr) : fr;
  if (vars) s = s.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? String(vars[k]) : m));
  return s;
}

/** Mark a text to be translated later with `tr` (constant tables built before the language is known). */
export const tk = (fr: string) => fr;

/** Locale for dates and numbers. */
export const locale = () => (i18n.lang === "en" ? "en-GB" : "fr-FR");
