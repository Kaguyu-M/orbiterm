import { afterEach, describe, expect, it } from "vitest";
import { i18n } from "./i18n.svelte";
import { ACTIONS, actionOf, comboOf, keysOf, label, refusal, type KeyMap } from "./shortcuts";

afterEach(() => {
  i18n.lang = "fr";
});

const key = (code: string, mods: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) =>
  ({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods }) as KeyboardEvent;

describe("comboOf", () => {
  it("names a key press, modifiers first", () => {
    expect(comboOf(key("KeyT", { ctrlKey: true, shiftKey: true }))).toBe("Ctrl+Shift+KeyT");
    expect(comboOf(key("F11"))).toBe("F11");
  });

  it("ignores a modifier alone", () => {
    expect(comboOf(key("ControlLeft", { ctrlKey: true }))).toBe("");
    expect(comboOf(key(""))).toBe("");
  });
});

describe("actions", () => {
  it("have no shortcut used twice by default", () => {
    const all = ACTIONS.flatMap((a) => a.keys);
    expect(new Set(all).size).toBe(all.length);
  });

  it("follow the user's choice before the default", () => {
    const first = ACTIONS.find((a) => a.keys.length > 0)!;
    const combo = first.keys[0];
    const [mods, code] = [combo.split("+").slice(0, -1), combo.split("+").pop()!];
    const press = key(code, { ctrlKey: mods.includes("Ctrl"), altKey: mods.includes("Alt"), shiftKey: mods.includes("Shift"), metaKey: mods.includes("Meta") });
    expect(actionOf(undefined, press)).toBe(first.id);
    const map: KeyMap = { [first.id]: ["Ctrl+Alt+F12"] };
    expect(keysOf(map, first.id)).toEqual(["Ctrl+Alt+F12"]);
    expect(actionOf(map, press)).toBeUndefined();
  });
});

describe("refusal", () => {
  it("accepts modifiers and function keys", () => {
    expect(refusal("Ctrl+KeyT")).toBe("");
    expect(refusal("Alt+Shift+Digit1")).toBe("");
    expect(refusal("F5")).toBe("");
    expect(refusal("Shift+Insert")).toBe("");
  });

  it("refuses a key that types something", () => {
    expect(refusal("KeyA")).not.toBe("");
    expect(refusal("Shift+KeyA")).not.toBe("");
  });
});

describe("label", () => {
  it("is readable in both languages", () => {
    expect(label("Ctrl+Shift+KeyT")).toBe("Ctrl+Maj+T");
    expect(label("Meta+Digit1")).toBe("Win+1");
    expect(label("Meta+Digit1", false)).toBe("Super+1");
    expect(label("Ctrl+Numpad5")).toBe("Ctrl+5 (pavé num.)");
    i18n.lang = "en";
    expect(label("Ctrl+Shift+Enter")).toBe("Ctrl+Shift+Enter");
    expect(label("Ctrl+Numpad5")).toBe("Ctrl+5 (numpad)");
  });
});
