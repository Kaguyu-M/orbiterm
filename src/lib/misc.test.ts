// Small pure helpers: update check, file list selection, terminal colours and keywords
import { describe, expect, it } from "vitest";
import { matches } from "./highlight";
import { clickSelect, countLabel } from "./selection";
import { luminance, parseScheme, withAlpha } from "./termthemes";
import { isNewer } from "./update";

describe("isNewer", () => {
  it("compares versions as numbers", () => {
    expect(isNewer("1.0.10", "1.0.9")).toBe(true);
    expect(isNewer("v1.1.0", "1.0.11")).toBe(true);
    expect(isNewer("1.0.9", "1.0.10")).toBe(false);
    expect(isNewer("1.0.11", "v1.0.11")).toBe(false);
    expect(isNewer("1.0.11.1", "1.0.11")).toBe(true);
  });
});

describe("clickSelect", () => {
  const order = ["a", "b", "c", "d"];
  const none = { ids: [], anchor: null };
  const plain = { ctrlKey: false, metaKey: false, shiftKey: false };

  it("selects one row on a plain click", () => {
    expect(clickSelect(order, { ids: ["a", "b"], anchor: "a" }, "c", plain)).toEqual({ ids: ["c"], anchor: "c" });
  });

  it("toggles with Ctrl", () => {
    const s = clickSelect(order, { ids: ["a"], anchor: "a" }, "c", { ...plain, ctrlKey: true });
    expect(s).toEqual({ ids: ["a", "c"], anchor: "c" });
    expect(clickSelect(order, s, "a", { ...plain, ctrlKey: true }).ids).toEqual(["c"]);
  });

  it("selects a range with Shift, added with Ctrl+Shift", () => {
    expect(clickSelect(order, { ids: ["d"], anchor: "d" }, "b", { ...plain, shiftKey: true })).toEqual({ ids: ["b", "c", "d"], anchor: "d" });
    expect(clickSelect(order, { ids: ["a"], anchor: "c" }, "d", { ...plain, shiftKey: true, ctrlKey: true }).ids).toEqual(["a", "c", "d"]);
    // no anchor yet: a plain selection
    expect(clickSelect(order, none, "b", { ...plain, shiftKey: true })).toEqual({ ids: ["b"], anchor: "b" });
  });

  it("names the selection", () => {
    expect(countLabel(["notes.txt"])).toBe("« notes.txt »");
    expect(countLabel(["a", "b"])).toBe("2 éléments");
  });
});

describe("terminal colours", () => {
  it("measures luminance", () => {
    expect(luminance("#000000")).toBe(0);
    expect(luminance("#ffffff")).toBeCloseTo(1);
    expect(luminance("pas une couleur")).toBe(0);
  });

  it("adds an opacity", () => {
    expect(withAlpha("#102030", 0.5)).toBe("rgba(16, 32, 48, 0.5)");
    expect(withAlpha("#102030", 3)).toBe("rgba(16, 32, 48, 1)");
    expect(withAlpha("red", 0.5)).toBe("red");
  });

  it("imports a Windows Terminal scheme", () => {
    const json = JSON.stringify({ schemes: [{ name: "Campbell", background: "#0C0C0C", foreground: "#CCCCCC", cursorColor: "#FFFFFF", purple: "#881798", nope: "#123456", red: "rouge" }] });
    expect(parseScheme(json)).toEqual({ name: "Campbell", colors: { background: "#0c0c0c", foreground: "#cccccc", cursor: "#ffffff", magenta: "#881798" } });
  });

  it("refuses what is not a scheme", () => {
    expect(parseScheme("pas du JSON")).toBeNull();
    expect(parseScheme(JSON.stringify({ red: "#ff0000" }))).toBeNull();
    expect(parseScheme(JSON.stringify({ background: "#000000" }))?.name).toBe("Thème importé");
  });
});

describe("terminal keywords", () => {
  const kinds = (text: string) => matches(text).map(([i, n, k]) => [text.slice(i, i + n), k]);

  it("colours states, addresses and dates", () => {
    expect(kinds("nginx.service failed, sshd running")).toEqual([
      ["failed", "err"],
      ["running", "ok"],
    ]);
    expect(kinds("from 192.168.1.20:5422 at 2026-12-12 10:31:02")).toEqual([
      ["192.168.1.20:5422", "net"],
      ["2026-12-12 10:31:02", "time"],
    ]);
    expect(kinds("lien aa:bb:cc:dd:ee:ff et fe80::1")).toEqual([
      ["fe80::1", "net"],
      ["aa:bb:cc:dd:ee:ff", "net"],
    ]);
  });

  it("does not colour inside a word", () => {
    expect(kinds("errorless okay")).toEqual([]);
  });

  it("colours a plain shell prompt", () => {
    expect(kinds("root@srv:/etc# ls")).toEqual([
      ["root", "root"],
      ["@", "root"],
      ["srv", "host"],
      ["/etc", "path"],
    ]);
  });

  it("gives a URL priority over the words inside it", () => {
    expect(kinds("voir https://example.com/error")).toEqual([["https://example.com/error", "url"]]);
  });
});
