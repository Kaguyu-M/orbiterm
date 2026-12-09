<script lang="ts">
  import { tr } from "./i18n.svelte";
  // VNC viewer (noVNC) connected to the backend WebSocket bridge of the tab.
  import { clipRead } from "./clipboard";
  import type RFB from "@novnc/novnc";
  import Icon from "./Icon.svelte";
  import { api, IS_WINDOWS, type Session } from "./api";
  import { app, type Tab } from "./app.svelte";

  let { tab, active }: { tab: Tab; active: boolean } = $props();

  let screen: HTMLDivElement;
  let rfb: RFB | null = null;
  let rfbModule: Promise<typeof RFB> | null = null;
  let status = $state("");
  let connected = $state(false);
  // svelte-ignore state_referenced_locally
  let scale = $state(tab.session.extra?.vnc_scale !== "0");
  // svelte-ignore state_referenced_locally
  let viewOnly = $state(tab.session.extra?.vnc_viewonly === "1");
  let desktop = $state("");
  let attachedTo: string | null = null;

  /**
   * noVNC, loaded with the first VNC tab. When its module loads it tries a WebCodecs H.264
   * decode; with WebKitGTK that goes through GStreamer and, with some decoders (gst-libav,
   * openh264), aborts the web process: the whole window stayed blank at start. VNC does not
   * need WebCodecs (noVNC then uses its other encodings), so Linux hides it from noVNC.
   */
  function loadRfb(): Promise<typeof RFB> {
    if (!rfbModule) {
      if (!IS_WINDOWS) {
        try {
          delete (window as { VideoDecoder?: unknown }).VideoDecoder;
        } catch {
          /* not removable: noVNC keeps it */
        }
      }
      rfbModule = import("@novnc/novnc").then((m) => m.default);
    }
    return rfbModule;
  }

  const s = (): Session => tab.session;
  const saved = () => !!s().id && s().remember_password;

  /** the server refused the authentication (the tab ends as an error) */
  let failed = false;

  async function start(connId: string) {
    rfb?.disconnect();
    connected = false;
    failed = false;
    status = tr("Connexion au serveur VNC…");
    const url = await api.vncUrl(connId);
    let stored = saved() ? await api.vncPasswordGet(s().id).catch(() => null) : null;
    const Rfb = await loadRfb();
    const r = new Rfb(screen, url, { wsProtocols: ["binary"] });
    rfb = r;
    r.scaleViewport = scale;
    r.viewOnly = viewOnly;
    r.background = "#1e1e1e";
    r.addEventListener("connect", () => {
      connected = true;
      status = "";
      if (active) r.focus();
    });
    r.addEventListener("desktopname", (e) => (desktop = (e as CustomEvent).detail.name));
    r.addEventListener("credentialsrequired", async () => {
      if (stored) {
        r.sendCredentials({ password: stored });
        stored = null; // used once: a refusal asks again
        return;
      }
      const a = await app.ask(
        tr("Mot de passe VNC pour {target}", { target: `${s().host}:${s().port}` }),
        "",
        true,
        s().id ? tr("Mémoriser dans le trousseau du système") : undefined,
        saved(),
      );
      if (!a) {
        r.disconnect();
        return;
      }
      if (s().id && a.checked) await api.vncPasswordSet(s().id, a.value).catch(() => {});
      r.sendCredentials({ password: a.value });
    });
    r.addEventListener("securityfailure", (e) => {
      const reason = (e as CustomEvent).detail.reason || tr("authentification refusée");
      failed = true;
      status = tr("Échec : {msg}", { msg: reason });
      if (s().id) api.vncPasswordSet(s().id, null).catch(() => {});
    });
    r.addEventListener("disconnect", (e) => {
      connected = false;
      if (rfb !== r) return;
      if (!failed) status = (e as CustomEvent).detail.clean ? tr("Déconnecté.") : tr("Connexion perdue.");
      tab.state = failed ? "error" : "closed";
    });
  }

  $effect(() => {
    const id = tab.connId;
    if (id && id !== attachedTo && screen) {
      attachedTo = id;
      start(id).catch((e) => (status = tr("Échec : {msg}", { msg: e?.message ?? String(e) })));
    }
  });

  $effect(() => {
    if (rfb) {
      rfb.scaleViewport = scale;
      rfb.viewOnly = viewOnly;
    }
  });

  $effect(() => {
    if (active && connected) rfb?.focus();
  });

  $effect(() => () => rfb?.disconnect());

  async function pasteClipboard() {
    const text = await clipRead().catch(() => "");
    if (text) rfb?.clipboardPasteFrom(text);
  }
</script>

<div class="vnc">
  <div class="bar">
    <Icon name="vnc" size={16} />
    <span class="title">{desktop || `${s().host}:${s().port}`}</span>
    <button title={tr("Envoyer Ctrl+Alt+Suppr")} disabled={!connected || viewOnly} onclick={() => rfb?.sendCtrlAltDel()}>{tr("Ctrl+Alt+Suppr")}</button>
    <button title={tr("Envoyer le presse-papiers local au serveur")} disabled={!connected} onclick={pasteClipboard}><Icon name="copy" size={14} /> {tr("Presse-papiers")}</button>
    <label class="chk"><input type="checkbox" bind:checked={scale} /> {tr("Ajuster")}</label>
    <label class="chk"><input type="checkbox" bind:checked={viewOnly} /> {tr("Lecture seule")}</label>
    <span class="state" class:ok={connected}>{connected ? tr("● connecté") : status}</span>
  </div>
  <div class="screen" bind:this={screen} data-vnc></div>
  {#if !connected && status}
    <div class="msg">{status}</div>
  {/if}
</div>

<style>
  .vnc {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    background: #1e1e1e;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 8px;
    background: var(--chrome);
    border-bottom: 1px solid var(--chrome-border);
  }
  .bar button {
    padding: 1px 8px;
  }
  .title {
    font-weight: 600;
    margin-right: 6px;
  }
  .chk {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .state {
    margin-left: auto;
    color: var(--muted);
  }
  .state.ok {
    color: var(--ok);
  }
  .screen {
    flex: 1;
    min-height: 0;
    position: relative;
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
