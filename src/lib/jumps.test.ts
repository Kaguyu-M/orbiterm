import { describe, expect, it } from "vitest";
import type { Session } from "./api";
import { hopLabel, jumpError, jumpHops } from "./jumps";

const session = (extra: Record<string, string>, username = "moi") => ({ username, extra }) as unknown as Session;

describe("jumpHops", () => {
  it("is empty without a jump host", () => {
    expect(jumpHops(session({}))).toEqual([]);
    expect(jumpHops(session({ jump_host: "none" }))).toEqual([]);
  });

  it("reads a ProxyJump chain with the session defaults", () => {
    const s = session({ jump_host: "admin@bastion:2222, interne", jump_port: "2200" });
    expect(jumpHops(s)).toEqual([
      { user: "admin", host: "bastion", port: 2222 },
      { user: "moi", host: "interne", port: 2200 },
    ]);
  });

  it("uses jump_user before the session account", () => {
    expect(jumpHops(session({ jump_host: "gw", jump_user: "relais" }))).toEqual([{ user: "relais", host: "gw", port: 22 }]);
  });

  it("reads IPv6 addresses, bracketed with a port or bare", () => {
    expect(jumpHops(session({ jump_host: "[fe80::1]:2022" }))).toEqual([{ user: "moi", host: "fe80::1", port: 2022 }]);
    expect(jumpHops(session({ jump_host: "fe80::1" }))).toEqual([{ user: "moi", host: "fe80::1", port: 22 }]);
  });

  it("accepts ssh:// addresses", () => {
    expect(jumpHops(session({ jump_host: "ssh://root@gw/" }))).toEqual([{ user: "root", host: "gw", port: 22 }]);
  });

  it("refuses an invalid chain as a whole", () => {
    expect(jumpHops(session({ jump_host: "gw:0" }))).toEqual([]);
    expect(jumpHops(session({ jump_host: "gw:70000" }))).toEqual([]);
    expect(jumpHops(session({ jump_host: "a b" }))).toEqual([]);
    expect(jumpHops(session({ jump_host: "gw,,interne" }))).toEqual([]);
  });
});

describe("hopLabel", () => {
  it("omits port 22 and brackets IPv6", () => {
    expect(hopLabel({ user: "admin", host: "gw", port: 22 })).toBe("admin@gw");
    expect(hopLabel({ user: "", host: "fe80::1", port: 2022 })).toBe("[fe80::1]:2022");
  });
});

describe("jumpError", () => {
  it("accepts up to 8 hops", () => {
    expect(jumpError(session({ jump_host: "" }))).toBe("");
    expect(jumpError(session({ jump_host: Array(8).fill("h").join(",") }))).toBe("");
    expect(jumpError(session({ jump_host: Array(9).fill("h").join(",") }))).not.toBe("");
  });

  it("explains an invalid chain", () => {
    expect(jumpError(session({ jump_host: "gw:0" }))).toMatch(/Rebonds invalides/);
  });
});
