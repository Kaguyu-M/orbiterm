import { tr } from "./i18n.svelte";
// Chain of SSH jump hosts of a session (extra jump_host), written like OpenSSH's ProxyJump:
// "[user@]host[:port]" separated by commas, crossed in that order. Mirror of
// src-tauri/src/jumpchain.rs, used to name the hop a password is asked for.

import type { Session } from "./api";

export interface Hop {
  user: string;
  host: string;
  port: number;
}

/** The hops of `s` (jump_user / jump_port are the defaults); [] when none or invalid. */
export function jumpHops(s: Session): Hop[] {
  const spec = (s.extra?.jump_host ?? "").trim();
  if (!spec || spec.toLowerCase() === "none") return [];
  const defUser = (s.extra?.jump_user ?? "").trim() || s.username.trim();
  const defPort = Number((s.extra?.jump_port ?? "").trim()) || 22;
  const hops: Hop[] = [];
  for (const raw of spec.split(",")) {
    let item = raw.trim().replace(/^ssh:\/\//, "").replace(/\/+$/, "");
    if (!item || /\s/.test(item)) return [];
    let user = "";
    const at = item.lastIndexOf("@");
    if (at >= 0) {
      user = item.slice(0, at);
      item = item.slice(at + 1);
    }
    let host = item;
    let port: number | undefined;
    const v6 = /^\[([^\]]+)\](?::(\d+))?$/.exec(item);
    if (v6) {
      host = v6[1];
      if (v6[2]) port = Number(v6[2]);
    } else if ((item.match(/:/g) ?? []).length === 1) {
      const [h, p] = item.split(":");
      host = h;
      port = Number(p);
    }
    if (!host || (port !== undefined && !(port > 0 && port < 65536))) return [];
    hops.push({ user: user || defUser, host, port: port ?? defPort });
  }
  return hops;
}

/** "user@host" or "user@host:port" */
export function hopLabel(h: Hop): string {
  const host = h.host.includes(":") ? `[${h.host}]` : h.host;
  return `${h.user ? h.user + "@" : ""}${host}${h.port === 22 ? "" : ":" + h.port}`;
}

/** Why the chain of `s` is invalid ("" when it is fine or empty), for the session dialog. */
export function jumpError(s: Session): string {
  const spec = (s.extra?.jump_host ?? "").trim();
  if (!spec || spec.toLowerCase() === "none") return "";
  if (jumpHops(s).length === 0) return tr("Rebonds invalides : « hôte », « compte@hôte:port », séparés par des virgules.");
  if (jumpHops(s).length > 8) return tr("8 rebonds au plus.");
  return "";
}
