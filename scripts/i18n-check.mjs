// Checks the interface translations: every text passed to tr()/tk() in src/ must have its
// English entry in src/lib/i18n-en.ts, and a text built with ${…} must use {name} variables instead.
// Usage: node scripts/i18n-check.mjs [--unused]
import fs from "node:fs";
import path from "node:path";

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname.replace(/^\/(\w:)/, "$1")), "..");
const enSrc = fs.readFileSync(path.join(root, "src/lib/i18n-en.ts"), "utf8");
const body = enSrc.slice(enSrc.indexOf("{", enSrc.indexOf("export const EN")), enSrc.lastIndexOf("}") + 1);
const EN = new Function(`return ${body}`)();

const files = [];
(function walk(d) {
  for (const e of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, e.name);
    if (e.isDirectory()) walk(p);
    else if (/\.(svelte|ts)$/.test(e.name) && !e.name.startsWith("i18n")) files.push(p);
  }
})(path.join(root, "src"));

const used = new Set();
const errors = [];
const call = /\b(tr|tk)\(\s*(?:"((?:\\.|[^"\\])*)"|'((?:\\.|[^'\\])*)'|`((?:\\.|[^`\\])*)`)/g;
for (const f of files) {
  const src = fs.readFileSync(f, "utf8");
  for (const m of src.matchAll(call)) {
    const raw = m[2] ?? m[3] ?? m[4];
    const line = src.slice(0, m.index).split("\n").length;
    const where = `${path.relative(root, f)}:${line}`;
    if (m[4] !== undefined && m[4].includes("${")) {
      errors.push(`${where} : texte construit avec \${…}, utiliser {nom} : ${raw}`);
      continue;
    }
    const key = new Function(`return ${m[2] !== undefined ? `"${raw}"` : m[3] !== undefined ? `'${raw}'` : `\`${raw}\``}`)();
    used.add(key);
    if (!(key in EN)) errors.push(`${where} : traduction anglaise manquante : ${JSON.stringify(key)}`);
    else {
      const a = [...key.matchAll(/\{(\w+)\}/g)].map((x) => x[1]).sort().join();
      const b = [...EN[key].matchAll(/\{(\w+)\}/g)].map((x) => x[1]).sort().join();
      if (a !== b) errors.push(`${where} : variables différentes entre ${JSON.stringify(key)} et ${JSON.stringify(EN[key])}`);
    }
  }
}
if (process.argv.includes("--unused")) for (const k of Object.keys(EN)) if (!used.has(k)) console.log("inutilisée :", JSON.stringify(k));
for (const e of errors) console.error(e);
console.log(`${used.size} textes, ${Object.keys(EN).length} traductions, ${errors.length} problème(s)`);
process.exit(errors.length ? 1 : 0);
