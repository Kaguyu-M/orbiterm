<script lang="ts" module>
  /** KeyboardEvent.code → scancode set 1 (0xE0xx = extended). Physical keys: the remote layout applies. */
  const SC: Record<string, number> = {
    Escape: 0x01, Digit1: 0x02, Digit2: 0x03, Digit3: 0x04, Digit4: 0x05, Digit5: 0x06, Digit6: 0x07, Digit7: 0x08,
    Digit8: 0x09, Digit9: 0x0a, Digit0: 0x0b, Minus: 0x0c, Equal: 0x0d, Backspace: 0x0e, Tab: 0x0f,
    KeyQ: 0x10, KeyW: 0x11, KeyE: 0x12, KeyR: 0x13, KeyT: 0x14, KeyY: 0x15, KeyU: 0x16, KeyI: 0x17, KeyO: 0x18,
    KeyP: 0x19, BracketLeft: 0x1a, BracketRight: 0x1b, Enter: 0x1c, ControlLeft: 0x1d,
    KeyA: 0x1e, KeyS: 0x1f, KeyD: 0x20, KeyF: 0x21, KeyG: 0x22, KeyH: 0x23, KeyJ: 0x24, KeyK: 0x25, KeyL: 0x26,
    Semicolon: 0x27, Quote: 0x28, Backquote: 0x29, ShiftLeft: 0x2a, Backslash: 0x2b,
    KeyZ: 0x2c, KeyX: 0x2d, KeyC: 0x2e, KeyV: 0x2f, KeyB: 0x30, KeyN: 0x31, KeyM: 0x32, Comma: 0x33, Period: 0x34,
    Slash: 0x35, ShiftRight: 0x36, NumpadMultiply: 0x37, AltLeft: 0x38, Space: 0x39, CapsLock: 0x3a,
    F1: 0x3b, F2: 0x3c, F3: 0x3d, F4: 0x3e, F5: 0x3f, F6: 0x40, F7: 0x41, F8: 0x42, F9: 0x43, F10: 0x44,
    NumLock: 0x45, ScrollLock: 0x46, Numpad7: 0x47, Numpad8: 0x48, Numpad9: 0x49, NumpadSubtract: 0x4a,
    Numpad4: 0x4b, Numpad5: 0x4c, Numpad6: 0x4d, NumpadAdd: 0x4e, Numpad1: 0x4f, Numpad2: 0x50, Numpad3: 0x51,
    Numpad0: 0x52, NumpadDecimal: 0x53, IntlBackslash: 0x56, F11: 0x57, F12: 0x58, IntlRo: 0x73, IntlYen: 0x7d,
    NumpadEnter: 0xe01c, ControlRight: 0xe01d, NumpadDivide: 0xe035, PrintScreen: 0xe037, AltRight: 0xe038,
    Home: 0xe047, ArrowUp: 0xe048, PageUp: 0xe049, ArrowLeft: 0xe04b, ArrowRight: 0xe04d, End: 0xe04f,
    ArrowDown: 0xe050, PageDown: 0xe051, Insert: 0xe052, Delete: 0xe053, MetaLeft: 0xe05b, MetaRight: 0xe05c,
    // older WebKitGTK names the Super keys after their former DOM code
    OSLeft: 0xe05b, OSRight: 0xe05c, ContextMenu: 0xe05d,
  };
</script>

<script lang="ts">
  import { tr } from "./i18n.svelte";
  import { PcmPlayer } from "./audio";
  // Embedded RDP session: the remote desktop drawn in a canvas, fed by the backend (IronRDP).
  import { clipRead, clipWrite } from "./clipboard";
  import { onMount } from "svelte";
  import { availableMonitors, currentMonitor, cursorPosition, getCurrentWindow, monitorFromPoint, PhysicalPosition, PhysicalSize } from "@tauri-apps/api/window";
  import Icon from "./Icon.svelte";
  import { api, IS_WINDOWS, RDP_KEYS_DEFAULT, type Session } from "./api";
  import { listen } from "@tauri-apps/api/event";
  import { app, type Tab } from "./app.svelte";
  import RemoteInfo from "./RemoteInfo.svelte";
  import { createSurface, type Surface } from "./surface";
  import { GpuCompositor, gpuCapable, hardwareH264 } from "./gfxgpu";

  let { tab, active }: { tab: Tab; active: boolean } = $props();

  let box: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  // the remote desktop picture: WebGL texture (GPU) or 2D canvas (fallback, or pref rdpGpu off)
  let surf: Surface | null = null;
  let surfCanvas: HTMLCanvasElement | null = null;
  function surface(): Surface {
    if (!surf || surfCanvas !== canvas) {
      surfCanvas = canvas;
      // GPU context restored after a loss: ask the backend for the whole desktop again
      surf = createSurface(canvas, app.prefs.rdpGpu, () => tab.connId && attach(tab.connId));
    }
    return surf;
  }
  let ws: WebSocket | null = null;
  let attachedTo: string | null = null;

  // Graphics pipeline composited here: surfaces composited in WebGL like the Windows client, with
  // H.264 decoded by the graphics card (WebCodecs) on Windows, by GStreamer in the backend on
  // Linux (YUV planes converted here). Asked of the backend when the tab
  // opens (session option rdp_gpu = "0" to keep the backend's picture); any failure gives the
  // picture back to the backend.
  let gpu: GpuCompositor | null = null;
  let gpuFrames = 0;
  let gpuPresent = false;
  let gpuNote = "";
  /** H.264 decoded by the tab (Windows with a hardware decoder), else by Orbiterm */
  let tabDecodes = false;
  /** Can the tab composite the pipeline? "" when it can, else why not. */
  function gpuWhyNot(): string {
    if (!app.prefs.rdpGpu) return tr("dessin GPU désactivé");
    if (tab.session.extra?.rdp_gpu === "0") return tr("désactivé pour cette session");
    const s = surface();
    if (!s.gl2) return tr("pas de WebGL 2 (dessin {kind})", { kind: s.kind });
    // Windows: the tab decodes H.264 (WebCodecs); Linux: the backend decodes it (GStreamer)
    if (!gpuCapable(s.gl2, IS_WINDOWS)) return tr("pas de décodeur WebCodecs");
    return "";
  }
  function gpuWanted(): boolean {
    return gpuWhyNot() === "";
  }
  function setGpu(on: boolean) {
    gpu?.dispose();
    gpu = null;
    gpuFrames = 0;
    const gl = surf?.gl2;
    if (on && gl) {
      gpu = new GpuCompositor(gl, {
        frameDone: gpuFrameDone,
        failed: (reason) => {
          console.warn("RDP : composition GPU arrêtée :", reason);
          gpuNote = reason;
          gpu = null;
          send({ t: "g", on: false });
        },
      });
    } else if (surf && desk.w) {
      surf.resize(desk.w, desk.h);
    }
    (window as unknown as { __orbitermRdpRenderer?: string }).__orbitermRdpRenderer = gpu ? "gfx-gpu" : surf?.kind; // tests
  }
  function gpuFrameDone(sent: number) {
    gpuFrames++;
    frameStats(sent);
    if (document.hidden) {
      // nothing is shown: acknowledged at once, so the server goes on
      send({ t: "a", n: gpuFrames });
      return;
    }
    if (gpuPresent) return;
    gpuPresent = true;
    requestAnimationFrame(() => {
      gpuPresent = false;
      gpu?.present(desk.w, desk.h);
      send({ t: "a", n: gpuFrames });
    });
  }
  let desk = $state({ w: 0, h: 0 });
  let view = $state({ w: 0, h: 0 }); // canvas CSS size
  let connected = $state(false);
  let status = $state("");
  let full = $state(false);
  let focused = $state(false);
  const pressed = new Set<number>();
  let needSync = true;
  // svelte-ignore state_referenced_locally
  const fit = (tab.session.extra?.rdp_size || "fit") === "fit";

  // shared clipboard (CLIPRDR): the remote copies arrive as {t:"clip"}, ours are sent when they change
  // svelte-ignore state_referenced_locally
  const shareClip = (tab.session.extra?.rdp_clipboard ?? "1") !== "0";
  let lastClip: string | null = null;
  async function syncClip() {
    if (!shareClip || !connected) return;
    const text = await clipRead().catch(() => "");
    if (text && text !== lastClip) {
      lastClip = text;
      send({ t: "clip", s: text });
    }
  }

  function send(m: object) {
    if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(m));
  }

  /** Canvas display size: remote pixels → physical pixels, never larger than the tab. */
  function layout() {
    if (!box || !desk.w) return;
    const dpr = window.devicePixelRatio || 1;
    const cw = box.clientWidth, ch = box.clientHeight;
    const s = Math.min(cw / (desk.w / dpr), ch / (desk.h / dpr), 1);
    view = { w: Math.floor((desk.w / dpr) * s), h: Math.floor((desk.h / dpr) * s) };
  }

  // display scale sent to the server (session option rdp_scale: "auto" follows this screen, "100")
  // svelte-ignore state_referenced_locally
  const autoScale = tab.session.extra?.rdp_scale !== "100";
  const scaleNow = () => (autoScale ? Math.round((window.devicePixelRatio || 1) * 100) : 100);
  let sentScale = 0;

  function requestFit() {
    if (!box || !connected) return;
    const dpr = window.devicePixelRatio || 1;
    const s = scaleNow();
    // the window moved to a screen with another scale: the server redraws at the new size
    const rescale = sentScale !== 0 && s !== sentScale;
    sentScale = s;
    if (!fit) {
      if (rescale) send({ t: "r", w: desk.w, h: desk.h, s });
      return;
    }
    const w = Math.round(box.clientWidth * dpr), h = Math.round(box.clientHeight * dpr);
    if (w >= 200 && h >= 200 && (w !== desk.w || h !== desk.h || rescale)) send({ t: "r", w, h, s });
  }

  const sound = new PcmPlayer();

  // frames are paced by this tab: the backend sends the next one once this one is on screen
  let ackQueued = false;
  // display statistics (hidden session option rdp_stats = "1", also read by the automated tests)
  // svelte-ignore state_referenced_locally
  const showStats = tab.session.extra?.rdp_stats === "1";
  // wire: KiB received from the server (cumulative), mode: 0 bitmaps, 1 graphics pipeline, 2 with H.264
  // rtt / kbps: the link as measured by the server (automatic quality), -1 = not measured
  // udp: the picture travels over the UDP transport (else TCP)
  const stat = { frames: 0, bytes: 0, total: 0, base: Infinity, lag: 0, maxLag: 0, since: 0, wire: 0, wire0: 0, mode: 0, rtt: -1, kbps: 0, udp: false };
  let statText = $state("");
  function frameEnd(sent: number) {
    if (!ackQueued) {
      ackQueued = true;
      requestAnimationFrame(() => {
        ackQueued = false;
        send({ t: "a" });
      });
    }
    frameStats(sent);
  }
  function frameStats(sent: number) {
    const now = performance.now();
    // `sent` is the backend's clock: it restarts on reconnection, so a lag no frame can
    // really have (over a minute) means the reference is stale, not that the image is late
    if (now - sent - stat.base > 60000) stat.base = Infinity;
    stat.base = Math.min(stat.base, now - sent);
    stat.lag = now - sent - stat.base;
    stat.maxLag = Math.max(stat.maxLag, stat.lag);
    stat.frames++;
    (window as unknown as { __orbitermRdpStats?: typeof stat }).__orbitermRdpStats = stat;
    if ((showStats || full) && now - stat.since >= 1000) {
      const s = (now - stat.since) / 1000;
      const codec = ["bitmaps", "GFX", "H.264"][stat.mode] ?? "?";
      const link = stat.rtt < 0 ? "" : ` · ${tr("lien")} ${stat.rtt} ms${stat.kbps ? `, ${stat.kbps >= 10000 ? Math.round(stat.kbps / 1000) : (stat.kbps / 1000).toFixed(1)} Mbit/s` : ""}`;
      statText = `${Math.round(stat.frames / s)} ${tr("i/s")} · ${tr("réseau")} ${((stat.wire - stat.wire0) / s / 1024).toFixed(2)} ${tr("Mo/s")} ${stat.udp ? "UDP" : "TCP"} · ${codec}${link} · ${tr("retard")} ${Math.round(stat.maxLag)} ms · ${gpuLabel()}`;
      Object.assign(stat, { frames: 0, bytes: 0, maxLag: 0, since: now, wire0: stat.wire });
    }
  }

  function gpuLabel(): string {
    if (gpu) {
      const s = gpu.stats;
      if (!tabDecodes) return "GPU (composition)";
      return `GPU H.264${s.pictures ? ` (${tr("décodage")} ${(s.decodeMs / s.pictures).toFixed(1)} ms)` : ""}`;
    }
    return (surf?.kind === "webgl" ? "GPU" : "2D") + (gpuNote ? ` (${tr("composition GPU arrêtée : {why}", { why: gpuNote })})` : "");
  }

  function onMessage(ev: MessageEvent) {
    if (typeof ev.data === "string") {
      try {
        const m = JSON.parse(ev.data);
        if (m.t === "g") setGpu(!!m.on);
        else if (m.t === "udp") stat.udp = !!m.on;
        else if (m.t === "clip" && typeof m.s === "string") {
          lastClip = m.s;
          clipWrite(m.s);
        }
      } catch {
        /* ignore */
      }
      return;
    }
    const buf = ev.data as ArrayBuffer;
    const dv = new DataView(buf);
    const t = dv.getUint8(0);
    if (gpu && t >= 20 && t <= 33) {
      gpu.message(buf);
      return;
    }
    if (gpu && t === 8) {
      if (buf.byteLength >= 10) {
        stat.wire = dv.getUint32(5, true);
        stat.mode = dv.getUint8(9);
      }
      gpu.endFrame(dv.getUint32(1, true));
      return;
    }
    if (t >= 20 && t <= 33) return; // commands for a compositor that stopped
    if (t === 1 && surf && !gpu) {
      const x = dv.getUint16(1, true), y = dv.getUint16(3, true), w = dv.getUint16(5, true), h = dv.getUint16(7, true);
      surf.put(x, y, w, h, new Uint8Array(buf, 9, w * h * 4));
      stat.bytes += buf.byteLength;
      stat.total += buf.byteLength;
    } else if (t === 8) {
      surf?.present();
      if (buf.byteLength >= 10) {
        stat.wire = dv.getUint32(5, true);
        stat.mode = dv.getUint8(9);
      }
      frameEnd(dv.getUint32(1, true));
    } else if (t === 9) {
      stat.rtt = dv.getUint32(1, true);
      stat.kbps = dv.getUint32(5, true);
    } else if (t === 6) {
      // counter read by the automated tests
      const w = window as unknown as { __orbitermAudioBytes?: number };
      w.__orbitermAudioBytes = (w.__orbitermAudioBytes ?? 0) + buf.byteLength - 6;
      sound.play(dv.getUint8(1), dv.getUint32(2, true), new DataView(buf, 6));
    } else if (t === 7) {
      sound.volume(dv.getUint16(1, true), dv.getUint16(3, true));
    } else if (t === 2) {
      desk = { w: dv.getUint16(1, true), h: dv.getUint16(3, true) };
      surface().resize(desk.w, desk.h);
      (window as unknown as { __orbitermRdpRenderer?: string }).__orbitermRdpRenderer = surf?.kind; // tests
      layout();
    } else if (t === 3) {
      const hx = dv.getUint16(1, true), hy = dv.getUint16(3, true), w = dv.getUint16(5, true), h = dv.getUint16(7, true);
      if (!w || !h) return;
      const c = document.createElement("canvas");
      c.width = w;
      c.height = h;
      c.getContext("2d")!.putImageData(new ImageData(new Uint8ClampedArray(buf.slice(9, 9 + w * h * 4)), w, h), 0, 0);
      canvas.style.cursor = `url(${c.toDataURL()}) ${hx} ${hy}, default`;
    } else if (t === 4) {
      canvas.style.cursor = "default";
    } else if (t === 5) {
      canvas.style.cursor = "none";
    }
  }

  async function attach(connId: string) {
    ws?.close();
    setGpu(false);
    connected = false;
    canvas.style.cursor = "";
    status = tr("Ouverture du bureau à distance…");
    const v = await api.rdpUrl(connId);
    desk = { w: v.width, h: v.height };
    // a new connection: its clock, its counters and its transport are not those of the previous one
    Object.assign(stat, { frames: 0, bytes: 0, base: Infinity, lag: 0, maxLag: 0, since: performance.now(), wire: 0, wire0: 0, rtt: -1, kbps: 0, udp: false });
    statText = "";
    const s = new WebSocket(v.url);
    s.binaryType = "arraybuffer";
    ws = s;
    s.onopen = () => {
      connected = true;
      status = "";
      // the session started with the scale of this screen
      sentScale = scaleNow();
      if (active) canvas.focus();
      const why = gpuWhyNot();
      // Windows: the tab decodes H.264 only with the graphics card, else Orbiterm does
      void (IS_WINDOWS && !why ? hardwareH264() : Promise.resolve(IS_WINDOWS)).then((dec) => {
        if (ws !== s) return;
        tabDecodes = dec;
        send({ t: "g", on: !why, why, dec });
      });
      setTimeout(requestFit, 300);
      syncClip();
    };
    s.onmessage = onMessage;
    s.onclose = () => {
      if (ws !== s) return;
      connected = false;
      // the remote pointer dies with the connection: a pointer the remote hid (Windows shutting
      // down) would otherwise stay invisible over the frozen image
      canvas.style.cursor = "";
      // the backend reason (server logoff, error…) arrives with term-closed
      if (closing) {
        // logoff requested from the bar: the server ending the connection is the expected outcome
        status = tr("Session distante fermée.");
        setTimeout(() => app.closeTab(tab), 1500);
        return;
      }
      setTimeout(() => {
        if (ws === s) status = tab.status ? tr("Bureau à distance déconnecté : {why}", { why: tab.status }) : tr("Bureau à distance déconnecté.");
      }, 150);
    };
  }

  $effect(() => {
    const id = tab.connId;
    if (id && id !== attachedTo && canvas) {
      attachedTo = id;
      attach(id).catch((e) => (status = tr("Échec : {msg}", { msg: e?.message ?? String(e) })));
    }
  });

  $effect(() => {
    if (active && connected) {
      layout();
      requestFit();
      canvas?.focus();
    }
  });

  // local clipboard → remote: checked while the tab is shown (the remote asks for the data on paste)
  $effect(() => {
    if (!shareClip || !active || !connected) return;
    syncClip();
    const t = setInterval(() => {
      if (document.hasFocus()) syncClip();
    }, 1000);
    return () => clearInterval(t);
  });

  onMount(() => {
    const ro = new ResizeObserver(() => {
      layout();
      requestFit(); // the backend waits until the size stops changing
    });
    ro.observe(box);
    // screen scale changes (window moved to another monitor, settings changed)
    let mq: MediaQueryList | null = null;
    const watchScale = () => {
      mq?.removeEventListener("change", onScale);
      mq = window.matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
      mq.addEventListener("change", onScale);
    };
    const onScale = () => {
      watchScale();
      layout();
      requestFit();
    };
    watchScale();
    // browsers start audio suspended until the user interacts with the page
    const wake = () => sound.resume();
    box.addEventListener("pointerdown", wake);
    box.addEventListener("keydown", wake);
    // the computer may have slept (see app.onWake): a pointer move to where it already is
    // makes the backend write, which fails at once on a connection that did not survive
    const probe = () => {
      if (lastPos) send({ t: "m", ...lastPos });
    };
    window.addEventListener("orbiterm-probe", probe);
    return () => {
      window.removeEventListener("orbiterm-probe", probe);
      ro.disconnect();
      mq?.removeEventListener("change", onScale);
      ws?.close();
      gpu?.dispose();
      sound.close();
      // tab closed in full screen: give the window back
      if (full) (multimon ? spanMonitors(false) : getCurrentWindow().setFullscreen(false)).catch(() => {});
      box.removeEventListener("pointerdown", wake);
      box.removeEventListener("keydown", wake);
    };
  });

  // --------------------------------------------------------- input
  function pos(e: MouseEvent) {
    const r = canvas.getBoundingClientRect();
    const x = Math.round(((e.clientX - r.left) * desk.w) / r.width);
    const y = Math.round(((e.clientY - r.top) * desk.h) / r.height);
    return { x: Math.max(0, Math.min(desk.w - 1, x)), y: Math.max(0, Math.min(desk.h - 1, y)) };
  }
  let moveQueued: { x: number; y: number } | null = null;
  let lastPos: { x: number; y: number } | null = null;
  function onMove(e: PointerEvent) {
    const first = !moveQueued;
    moveQueued = lastPos = pos(e);
    if (first)
      requestAnimationFrame(() => {
        if (moveQueued) send({ t: "m", ...moveQueued });
        moveQueued = null;
      });
  }
  function onButton(e: PointerEvent, down: boolean) {
    if (down) {
      canvas.focus();
      canvas.setPointerCapture(e.pointerId);
    }
    const b = e.button === 1 ? 1 : e.button === 2 ? 2 : 0;
    send({ t: "b", b, down, ...pos(e) });
    e.preventDefault();
  }
  function onWheel(e: WheelEvent) {
    e.preventDefault();
    const k = e.deltaMode === 1 ? 40 : e.deltaMode === 2 ? 800 : 1;
    const d = Math.max(-255, Math.min(255, Math.round((-e.deltaY * k * 120) / 100)));
    if (d) send({ t: "w", d, h: false, ...pos(e) });
  }
  function onKey(e: KeyboardEvent, up: boolean) {
    // Super/Windows keys: some engines give no usable `code` for them, only `key`
    const sc = SC[e.code] ?? (["Meta", "OS", "Super"].includes(e.key) ? (e.location === 2 ? 0xe05c : 0xe05b) : undefined);
    if (sc === undefined) return;
    e.preventDefault();
    e.stopPropagation();
    if (needSync) {
      needSync = false;
      send({ t: "s", caps: e.getModifierState("CapsLock"), num: e.getModifierState("NumLock"), scroll: e.getModifierState("ScrollLock") });
    }
    if (up) pressed.delete(sc);
    else pressed.add(sc);
    send({ t: "k", sc, up });
  }
  function releaseAll() {
    for (const sc of pressed) send({ t: "k", sc, up: true });
    pressed.clear();
    needSync = true;
  }

  async function pasteText() {
    const text = await clipRead().catch(() => "");
    if (text) send({ t: "u", s: text });
    canvas.focus();
  }

  // ---------------------------------------------------------------- log off
  // RDP has no "log off" message: the remote OS is asked to do it through its own
  // run dialog (Windows: Win+R → logoff ; Linux desktops: Alt+F2 → session logout).
  const LINUX_LOGOUT =
    "sh -c 'xfce4-session-logout --logout --fast || gnome-session-quit --logout --no-prompt || " +
    "qdbus org.kde.ksmserver /KSMServer logout 0 0 0 || loginctl terminate-session \"$XDG_SESSION_ID\"'";
  type RemoteOs = "windows" | "linux";
  let menuOpen = $state(false);
  let closing = $state(false);
  // svelte-ignore state_referenced_locally
  let knownOs: RemoteOs | "" = $state((tab.session.extra?.rdp_os as RemoteOs) || "");
  const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
  const tap = (...sc: number[]) => {
    for (const k of sc) send({ t: "k", sc: k, up: false });
    for (const k of [...sc].reverse()) send({ t: "k", sc: k, up: true });
  };

  async function logoff(os: RemoteOs) {
    menuOpen = false;
    const label = os === "windows" ? "Windows" : "Linux";
    if (!(await app.confirm(tr("Fermer la session {os} de {user} sur {host} ? Les programmes ouverts dans cette session seront fermés.", { os: label, user: tab.session.username || tr("l'utilisateur"), host: tab.session.host }))))
      return;
    releaseAll();
    canvas.focus();
    closing = true;
    if (os === "windows") {
      tap(0xe05b, 0x13); // Win+R
      await sleep(900);
      send({ t: "u", s: "logoff\n" });
    } else {
      tap(0x38, 0x3c); // Alt+F2
      await sleep(1000);
      send({ t: "u", s: LINUX_LOGOUT + "\n" });
    }
    // remembered for this saved session
    if (knownOs !== os) {
      knownOs = os;
      const s = app.store.sessions.find((x) => x.id === tab.session.id);
      if (s) {
        const copy = structuredClone($state.snapshot(s)) as Session;
        copy.extra = { ...copy.extra, rdp_os: os };
        api.sessionSave(copy).then(() => app.reload()).catch(() => {});
      }
    }
    // the server ends the connection once logged off
    setTimeout(() => (closing = false), 15000);
  }

  function disconnectOnly() {
    menuOpen = false;
    app.closeTab(tab);
  }

  // multi-monitor session: full screen covers every monitor (the remote desktop has their layout)
  // svelte-ignore state_referenced_locally
  const multimon = tab.session.extra?.rdp_size === "multimon";
  let before: { x: number; y: number; w: number; h: number; max: boolean } | null = null;

  async function spanMonitors(on: boolean) {
    const w = getCurrentWindow();
    if (on) {
      const ms = await availableMonitors();
      if (!ms.length) return w.setFullscreen(true);
      const left = Math.min(...ms.map((m) => m.position.x)), top = Math.min(...ms.map((m) => m.position.y));
      const right = Math.max(...ms.map((m) => m.position.x + m.size.width));
      const bottom = Math.max(...ms.map((m) => m.position.y + m.size.height));
      const [pos, size, max] = await Promise.all([w.outerPosition(), w.innerSize(), w.isMaximized()]);
      before = { x: pos.x, y: pos.y, w: size.width, h: size.height, max };
      if (max) await w.unmaximize();
      await w.setDecorations(false);
      await w.setPosition(new PhysicalPosition(left, top));
      await w.setSize(new PhysicalSize(right - left, bottom - top));
      await w.setAlwaysOnTop(true);
    } else {
      await w.setAlwaysOnTop(false);
      await w.setDecorations(true);
      if (before) {
        // inner size, then outer position once the frame is back
        await w.setSize(new PhysicalSize(before.w, before.h));
        await new Promise((r) => setTimeout(r, 100));
        await w.setPosition(new PhysicalPosition(before.x, before.y));
        if (before.max) await w.maximize();
      }
      before = null;
    }
  }

  // ------------------------------------------------- full screen like Windows Remote Desktop
  // Windows shortcuts (session option rdp_keys): "full" in full screen only (mstsc), "always", "never"
  // svelte-ignore state_referenced_locally
  const keysMode = tab.session.extra?.rdp_keys || RDP_KEYS_DEFAULT;
  // the whole window in full screen by another way (F11 on another tab, a window manager…)
  // counts as full screen too: the remote desktop then fills the screen all the same
  let winFull = $state(false);
  const capturing = $derived(
    connected && focused && active && !!tab.connId && (keysMode === "always" || (keysMode === "full" && (full || winFull))),
  );
  // capture on / off one after the other: sent at once, a quick focus change at the start of
  // full screen (blur, focus) could see "off" handled after "on" and leave the keys local
  let captureChain: Promise<unknown> = Promise.resolve();
  function setCapture(id: string, on: boolean) {
    captureChain = captureChain.then(() => api.rdpCaptureKeys(id, on)).catch(() => {});
  }
  $effect(() => {
    const id = tab.connId;
    if (!capturing || !id) return;
    setCapture(id, true);
    return () => setCapture(id, false);
  });
  onMount(() => {
    // Ctrl+Alt+Pause (caught by the keyboard hook) switches full screen, as in mstsc
    const un = listen<{ conn_id: string; action: string }>("rdp-hotkey", (e) => {
      if (e.payload.conn_id === tab.connId && e.payload.action === "toggle-full") toggleFull();
    });
    const w = getCurrentWindow();
    const sync = () => w.isFullscreen().then((f) => (winFull = f)).catch(() => {});
    sync();
    const unResize = w.onResized(sync);
    // F11 / menu "Plein écran" on this tab: the remote desktop's own full screen
    const onAsk = () => {
      if (active && connected) toggleFull();
    };
    window.addEventListener("orbiterm-rdp-full", onAsk);
    return () => {
      un.then((f) => f());
      unResize.then((f) => f());
      window.removeEventListener("orbiterm-rdp-full", onAsk);
    };
  });

  // connection bar: shown when full screen starts, then hidden unless pinned or hovered
  let pinned = $state(false);
  let barShown = $state(false);
  let barTimer: ReturnType<typeof setTimeout> | undefined;
  function peekBar(ms = 2500) {
    barShown = true;
    clearTimeout(barTimer);
    barTimer = setTimeout(() => (barShown = false), ms);
  }
  async function minimize() {
    await getCurrentWindow().minimize().catch(() => {});
  }

  // Moving the bar, as in mstsc: dragged along the top edge, it stays where it is left;
  // released over another monitor, the full screen goes to that monitor.
  let barX = $state(0);
  let fsbar: HTMLDivElement | undefined = $state();
  let drag: { x: number; from: number } | null = $state(null);
  function barDown(e: PointerEvent) {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button") || !fsbar) return;
    e.preventDefault();
    drag = { x: e.clientX, from: barX };
    fsbar.setPointerCapture(e.pointerId);
    clearTimeout(barTimer);
  }
  function barMove(e: PointerEvent) {
    if (!drag || !fsbar) return;
    const room = Math.max(0, (fsbar.parentElement!.clientWidth - fsbar.offsetWidth) / 2 - 8);
    barX = Math.max(-room, Math.min(room, drag.from + e.clientX - drag.x));
  }
  async function barUp(e: PointerEvent) {
    if (!drag) return;
    drag = null;
    fsbar?.releasePointerCapture(e.pointerId);
    // a session spread over every monitor already covers them all
    if (!multimon) await toMonitorUnderCursor().catch(() => {});
  }
  async function toMonitorUnderCursor() {
    const c = await cursorPosition();
    const [there, here] = await Promise.all([monitorFromPoint(c.x, c.y), currentMonitor()]);
    if (!there || !here || (there.position.x === here.position.x && there.position.y === here.position.y)) return;
    const w = getCurrentWindow();
    await w.setFullscreen(false);
    await new Promise((r) => setTimeout(r, 100));
    // maximized again on the new monitor: leaving full screen there gives the usual window
    const max = await w.isMaximized();
    if (max) await w.unmaximize();
    await w.setPosition(new PhysicalPosition(there.position.x + 40, there.position.y + 40));
    if (max) await w.maximize();
    await w.setFullscreen(true);
    barX = 0;
    peekBar();
    setTimeout(() => {
      layout();
      requestFit();
      canvas.focus();
    }, 250);
  }

  async function toggleFull() {
    full = !full;
    if (full) peekBar();
    if (multimon) await spanMonitors(full).catch(() => {});
    else await getCurrentWindow().setFullscreen(full).catch(() => {});
    setTimeout(() => {
      layout();
      requestFit();
      canvas.focus();
    }, 250);
  }
</script>

<div class="rdp" class:full>
  {#if full}
    <!-- full screen: connection bar like Windows Remote Desktop's, revealed at the top edge -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="fsbar"
      class:shown={pinned || barShown}
      class:dragging={!!drag}
      style:--dx="{barX}px"
      bind:this={fsbar}
      title={tr("Glisser pour déplacer la barre, ou vers un autre écran pour y passer le plein écran ; double-clic : quitter le plein écran")}
      data-rdp-fsbar
      onmouseenter={() => clearTimeout(barTimer)}
      onmouseleave={() => !pinned && !drag && peekBar(600)}
      onpointerdown={barDown}
      onpointermove={barMove}
      onpointerup={barUp}
      onpointercancel={barUp}
      ondblclick={(e) => !(e.target as HTMLElement).closest("button") && toggleFull()}
    >
      <button class="ico" class:on={pinned} title={pinned ? tr("Ne plus épingler la barre") : tr("Épingler la barre")} aria-label={tr("Épingler la barre")} onclick={() => { pinned = !pinned; canvas.focus(); }} data-rdp-pin>
        <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4"><path d="M6 2h4l-.5 4 2.5 2.5H4L6.5 6z" /><path d="M8 8.5V14" /></svg>
      </button>
      <span class="fsstat" title={tr("Images par seconde, débit réseau, codage de l'image")}>{statText || (desk.w ? `${desk.w}×${desk.h}` : "")}</span>
      <span class="fstitle">{tab.title}</span>
      {#if capturing}<span class="fskeys" title={IS_WINDOWS ? tr("Ctrl+Alt+Fin envoie Ctrl+Alt+Suppr · Ctrl+Alt+Pause quitte le plein écran") : tr("Super, Alt+Tab… vont à l'ordinateur distant")}>{tr("raccourcis → distant")}</span>{/if}
      <button class="ico" title={tr("Envoyer Ctrl+Alt+Suppr")} aria-label={tr("Envoyer Ctrl+Alt+Suppr")} onclick={() => { send({ t: "cad" }); canvas.focus(); }}>⌃⌥⌦</button>
      <button class="ico" title={tr("Réduire la fenêtre")} aria-label={tr("Réduire")} onclick={minimize} data-rdp-min>
        <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4"><path d="M3 12h10" /></svg>
      </button>
      <button class="ico" title={tr("Quitter le plein écran (Ctrl+Alt+Pause)")} aria-label={tr("Quitter le plein écran")} onclick={toggleFull} data-rdp-unfull>
        <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4"><rect x="3" y="5" width="8" height="8" /><path d="M5 5V3h8v8h-2" /></svg>
      </button>
      <button class="ico close" title={tr("Se déconnecter (la session reste ouverte sur l'ordinateur distant)")} aria-label={tr("Se déconnecter")} onclick={disconnectOnly}>
        <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.6"><path d="M4 4l8 8M12 4l-8 8" /></svg>
      </button>
    </div>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="fsedge" style:--dx="{barX}px" onmouseenter={() => peekBar()}></div>
  {/if}
  <div class="bar">
    <Icon name="rdp" size={16} />
    <span class="title">{tab.title}</span>
    <span class="dim info" title={statText || undefined}>{desk.w ? `${desk.w}×${desk.h}` : ""}{statText ? ` · ${statText}` : ""}</span>
    <button title={tr("Envoyer Ctrl+Alt+Suppr")} disabled={!connected} onclick={() => { send({ t: "cad" }); canvas.focus(); }}>{tr("Ctrl+Alt+Suppr")}</button>
    <button title={tr("Taper le texte du presse-papiers local dans la session")} disabled={!connected} onclick={pasteText}>
      <Icon name="copy" size={14} /> {tr("Coller le texte")}
    </button>
    <button title={full ? tr("Quitter le plein écran") : tr("Plein écran")} disabled={!connected} onclick={toggleFull}>
      {full ? tr("Quitter le plein écran") : tr("Plein écran")}
    </button>
    {#if capturing && !full}
      <span
        class="keys"
        title={IS_WINDOWS
          ? tr("La touche Windows, Alt+Tab… vont à l'ordinateur distant tant que le bureau distant a le clavier (cliquer en dehors pour les rendre à cet ordinateur). Ctrl+Alt+Fin envoie Ctrl+Alt+Suppr · Ctrl+Alt+Pause passe en plein écran")
          : tr("Super, Alt+Tab… vont à l'ordinateur distant tant que le bureau distant a le clavier")}
        data-rdp-keys-on>{tr("raccourcis → distant")}</span>
    {/if}
    {#if !connected && status}<span class="state">{status}</span>{/if}
    <div class="endwrap">
      <button
        class="end"
        data-rdp-end
        disabled={!connected || closing}
        title={tr("Fermer la session distante ou se déconnecter")}
        onclick={() => (menuOpen = !menuOpen)}
      >
        <Icon name="exit" size={14} /> {closing ? tr("Fermeture…") : tr("Fermer la session")} <span class="caret">▾</span>
      </button>
      {#if menuOpen}
        <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
        <div class="backdrop" onclick={() => (menuOpen = false)}></div>
        <div class="menu" role="menu">
          {#each (knownOs === "linux" ? ["linux", "windows"] : ["windows", "linux"]) as os (os)}
            <button role="menuitem" data-logoff={os} onclick={() => logoff(os as RemoteOs)}>
              <b>{tr("Fermer la session {os}", { os: os === "windows" ? "Windows" : "Linux" })}</b>
              <small>{tr("déconnecte l'utilisateur distant")}{knownOs === os ? tr(" — système de cette session") : ""}</small>
            </button>
          {/each}
          <hr />
          <button role="menuitem" onclick={disconnectOnly}>
            <b>{tr("Se déconnecter seulement")}</b>
            <small>{tr("ferme l'onglet, la session reste ouverte sur le serveur")}</small>
          </button>
        </div>
      {/if}
    </div>
  </div>
  {#if tab.connId && tab.session.extra?.rdp_monitor !== "0"}
    <RemoteInfo connId={tab.connId} visible={active && connected} extra={connected ? (focused ? tr("● clavier capturé") : tr("● connecté")) : ""} />
  {/if}
  <div class="screen" bind:this={box} data-rdp>
    <canvas
      bind:this={canvas}
      tabindex="0"
      style="width:{view.w}px;height:{view.h}px"
      onpointermove={onMove}
      onpointerdown={(e) => onButton(e, true)}
      onpointerup={(e) => onButton(e, false)}
      onwheel={onWheel}
      oncontextmenu={(e) => e.preventDefault()}
      onkeydown={(e) => onKey(e, false)}
      onkeyup={(e) => onKey(e, true)}
      onfocus={() => (focused = true)}
      onblur={() => {
        focused = false;
        releaseAll();
      }}
    ></canvas>
    {#if !connected && status}
      <div class="msg">{status}</div>
    {/if}
  </div>
</div>

<style>
  .rdp {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    background: #0f1115;
  }
  .rdp.full {
    position: fixed;
    z-index: 900;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 8px;
    background: var(--chrome);
    border-bottom: 1px solid var(--chrome-border);
  }
  /* full screen: the tab toolbar gives way to the connection bar */
  .full .bar {
    display: none;
  }
  .full :global([data-remote-info]) {
    display: none;
  }
  .fsbar {
    position: absolute;
    top: 0;
    left: 50%;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 4px;
    /* explicit width: with left: 50% the shrink-to-fit width would stop at half the screen
       and the texts would overlap on narrow (or highly scaled) screens */
    width: max-content;
    min-width: min(560px, 90vw);
    max-width: calc(100% - 16px);
    box-sizing: border-box;
    padding: 2px 4px;
    background: var(--chrome);
    border: 1px solid var(--chrome-border);
    border-top: none;
    border-radius: 0 0 6px 6px;
    box-shadow: 0 2px 8px var(--shadow);
    transform: translate(calc(-50% + var(--dx, 0px)), -100%);
    transition: transform 0.15s;
    cursor: grab;
    user-select: none;
  }
  .fsbar.shown {
    transform: translate(calc(-50% + var(--dx, 0px)), 0);
  }
  .fsbar.dragging {
    transition: none;
  }
  .fsbar:active {
    cursor: grabbing;
  }
  .fsbar button {
    cursor: default;
  }
  /* the edge that reveals the bar follows it */
  .fsedge {
    position: absolute;
    top: 0;
    left: calc(25% + var(--dx, 0px));
    right: calc(25% - var(--dx, 0px));
    height: 3px;
    z-index: 2;
  }
  .fstitle {
    flex: 1;
    text-align: center;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .fsstat,
  .fskeys {
    color: var(--muted);
    font-size: 11px;
    white-space: nowrap;
  }
  .fsstat {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .fsbar .ico {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 28px;
    height: 24px;
    padding: 0 6px;
    border: none;
    background: none;
    color: var(--text);
    font-size: 11px;
  }
  .fsbar .ico:hover,
  .fsbar .ico.on {
    background: var(--hover);
  }
  .fsbar .ico.close:hover {
    background: var(--danger);
    color: #fff;
  }
  .bar button {
    padding: 1px 8px;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .title {
    font-weight: 600;
  }
  .dim {
    color: var(--muted);
    margin-right: 6px;
  }
  /* one line whatever the statistics say: a bar that grows by a line shrinks the desktop,
     which the server then resizes again and again */
  .info {
    /* only the room the buttons leave: their layout never depends on this text */
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .state {
    color: var(--muted);
  }
  .keys {
    color: var(--muted);
    font-size: 11px;
    white-space: nowrap;
    cursor: help;
  }
  .endwrap {
    margin-left: auto;
    position: relative;
  }
  .bar .end {
    background: var(--danger);
    border-color: var(--danger);
    color: #fff;
  }
  .bar .end:hover:not(:disabled) {
    filter: brightness(1.1);
  }
  .caret {
    font-size: 10px;
    opacity: 0.85;
  }
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 10;
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 11;
    min-width: 300px;
    padding: 4px;
    background: var(--panel);
    border: 1px solid var(--chrome-border);
    border-radius: 6px;
    box-shadow: 0 4px 14px var(--shadow);
  }
  .bar .menu button {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    padding: 5px 10px;
    border: none;
    background: none;
    color: var(--text);
    text-align: left;
  }
  .bar .menu button:hover {
    background: var(--hover);
  }
  .menu small {
    color: var(--muted);
  }
  .menu hr {
    border: none;
    border-top: 1px solid var(--chrome-border);
    margin: 4px 0;
  }
  .screen {
    flex: 1;
    min-height: 0;
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  canvas {
    display: block;
    outline: none;
    image-rendering: auto;
    touch-action: none;
  }
  .msg {
    position: absolute;
    top: 50%;
    left: 0;
    right: 0;
    text-align: center;
    color: #bbb;
  }
</style>
