import { afterEach, describe, expect, it } from "vitest";
import { i18n, resolveLang, tr } from "./i18n.svelte";

afterEach(() => {
  i18n.lang = "fr";
});

describe("tr", () => {
  it("returns the French key in French", () => {
    expect(tr("Fermer")).toBe("Fermer");
  });

  it("translates in English", () => {
    i18n.lang = "en";
    expect(tr("Fermer")).toBe("Close");
  });

  it("falls back to French for an unknown text", () => {
    i18n.lang = "en";
    expect(tr("texte sans traduction")).toBe("texte sans traduction");
  });

  it("fills the values in both languages, leaving unknown names as they are", () => {
    expect(tr("{n} éléments", { n: 3 })).toBe("3 éléments");
    i18n.lang = "en";
    expect(tr("{n} éléments", { n: 3 })).toBe("3 items");
    expect(tr("{a} et {b}", { a: 1 })).toBe("1 et {b}");
  });
});

describe("resolveLang", () => {
  it("keeps an explicit choice", () => {
    expect(resolveLang("fr")).toBe("fr");
    expect(resolveLang("en")).toBe("en");
  });

  it("follows the system for auto", () => {
    expect(["fr", "en"]).toContain(resolveLang("auto"));
  });
});
