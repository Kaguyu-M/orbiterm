import { expect, it } from "vitest";
import { UI_THEMES, otherForm, otherTone, terminalOf, themeOf } from "./themes";
import { BUILTIN_THEMES, luminance } from "./termthemes";

it("has every classic theme in the modern form, with the same palette", () => {
  const classic = UI_THEMES.filter((t) => !t.modern);
  expect(classic).toHaveLength(8);
  for (const c of classic) {
    const m = themeOf(otherForm(c.id));
    expect([m.modern, m.skin, m.dark]).toEqual([true, c.skin, c.dark]);
    expect(otherForm(m.id)).toBe(c.id);
  }
});

it("switches between dark and light in the same form", () => {
  expect(otherTone("graphite", true)).toBe("graphite-light");
  expect(otherTone("modern-of-graphite-light", false)).toBe("modern-of-graphite");
  expect(otherTone("modern", true)).toBe("modern-light");
  expect(otherTone("system", false)).toBe("dark");
  expect(otherTone("cyber", true)).toBe("light");
  expect(otherTone("modern-of-ascii", true)).toBe("modern-of-light");
});

it("keeps the themes saved by earlier versions", () => {
  expect(["modern", "modern-light", "modern-dark"].map((id) => [themeOf(id).skin, themeOf(id).dark])).toEqual([["violet", null], ["violet", false], ["violet", true]]);
  expect(otherForm("modern-dark")).toBe("dark");
  expect(themeOf("inconnu").id).toBe("system");
});

it("gives every interface theme terminal colours of the same tone", () => {
  for (const t of UI_THEMES)
    for (const dark of t.dark === null ? [true, false] : [t.dark]) {
      const colors = BUILTIN_THEMES[terminalOf(t, dark)];
      expect(colors, t.id).toBeDefined();
      expect(luminance(colors.background) < 0.5, t.id).toBe(dark);
    }
});
