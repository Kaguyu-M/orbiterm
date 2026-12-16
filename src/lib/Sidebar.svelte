<script lang="ts">
  import { tr } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import SessionTree from "./SessionTree.svelte";
  import Logo from "./Logo.svelte";
  import SftpPanel from "./SftpPanel.svelte";
  import { theme } from "./theme.svelte";
  import type { ToolButton } from "./Toolbar.svelte";
  import { app, HOME, type SideTab } from "./app.svelte";

  /** foot of the icon rail (modern form, which has no toolbar) */
  let { tools: rail }: { tools: ToolButton[] } = $props();
  let filter = $state("");
  let quick = $state("");

  const sideTabs: Array<{ id: SideTab; label: string; icon: string }> = $derived([
    { id: "sessions", label: tr("Sessions"), icon: "star" },
    { id: "tools", label: tr("Outils"), icon: "tools" },
    { id: "macros", label: tr("Macros"), icon: "macro" },
    ...(app.hasSftp ? [{ id: "sftp" as const, label: "Sftp", icon: "sftp" }] : []),
  ]);

  $effect(() => {
    if (!app.hasSftp && app.sideTab === "sftp") app.sideTab = "sessions";
  });

  function pick(id: SideTab) {
    if (app.sideTab === id && app.prefs.sidebar) {
      app.prefs.sidebar = false; // clicking the current tab folds the panel (like the original)
    } else {
      app.sideTab = id;
      app.prefs.sidebar = true;
    }
    app.savePrefs();
  }

  function doQuick(e: SubmitEvent) {
    e.preventDefault();
    if (!quick.trim()) return;
    app.quickConnect(quick);
    quick = "";
  }

  /** modern form: one field filters the sessions, and Enter opens the first one or connects */
  function find(e: SubmitEvent) {
    e.preventDefault();
    const q = filter.trim();
    if (!q) return;
    const hit = q.includes("@") ? undefined : app.store.sessions.find((s) => `${s.name} ${s.host} ${s.username}`.toLowerCase().includes(q.toLowerCase()));
    if (hit) app.openSession(hit);
    else app.quickConnect(q);
    filter = "";
  }

  type Tool = { label: string; icon: string; action?: () => void; title?: string };
  const tools: Array<{ group: string; items: Tool[] }> = $derived([
    {
      group: tr("Terminaux locaux"),
      items: app.shells.map((sh) => ({
        label: sh.label,
        icon: sh.id.startsWith("wsl:") ? "wsl" : "shell",
        title: `${sh.program} ${sh.args.join(" ")}`,
        action: () => app.startLocalTerminal(sh.id),
      })),
    },
    {
      group: tr("Réseau"),
      items: [
        { label: tr("Scanner de ports"), icon: "scan", action: () => (app.netTool = "scan") },
        { label: tr("Ports ouverts / connexions"), icon: "ports", action: () => (app.netTool = "ports") },
        { label: tr("Wake-on-LAN"), icon: "wol", action: () => (app.netTool = "wol") },
        {
          label: tr("Gestionnaire de tunnels SSH"),
          icon: "tunnel",
          action: () => {
            app.refreshTunnels();
            app.showTunnels = true;
          },
        },
        {
          label: app.xserver?.running ? tr("Arrêter le serveur X") : tr("Démarrer le serveur X"),
          icon: app.xserver?.running ? "xserver" : "xserver_off",
          action: () => app.toggleX(),
        },
      ],
    },
    {
      group: tr("Serveurs intégrés"),
      items: [
        ...(
          [
            ["http", tr("Serveur HTTP"), "web"],
            ["tftp", tr("Serveur TFTP"), "network"],
            ["ftp", tr("Serveur FTP"), "ftp"],
            ["ssh", tr("Serveur SSH/SFTP"), "ssh"],
            ["telnet", tr("Serveur Telnet"), "telnet"],
            ["iperf", tr("Serveur Iperf"), "scan"],
            ["vnc", tr("Serveur VNC"), "vnc"],
          ] as const
        ).map(([k, l, icon]) => {
          const s = app.servers.find((x) => x.config.kind === k);
          return { label: s?.running ? tr("{name} (actif, port {port})", { name: l, port: s.port }) : l, icon, action: () => app.openServers(k) };
        }),
      ],
    },
    {
      group: "Orbiterm",
      items: [
        { label: tr("Importer des sessions…"), icon: "download", action: () => (app.showImport = true) },
        { label: tr("Configuration…"), icon: "settings", action: () => (app.showSettings = true) },
      ],
    },
  ]);
</script>

<div class="sidebar" class:folded={!app.prefs.sidebar}>
  {#if theme.modern}
  <nav class="rail">
    <button class="logo" title={tr("Accueil")} aria-label={tr("Accueil")} onclick={() => (app.activeKey = HOME)} data-rail="home"><Logo size={34} /></button>
    {#if !app.prefs.sidebar}
      <button class="add" title={tr("Nouvelle session")} aria-label={tr("Nouvelle session")} onclick={() => app.newSession()}><Icon name="plus" size={20} /></button>
    {/if}
    {#each sideTabs as t (t.id)}
      {@const on = app.sideTab === t.id && app.prefs.sidebar}
      <button class:on aria-pressed={on} title={t.label} aria-label={t.label} data-sidetab={t.id} onclick={() => pick(t.id)}><Icon name={t.id === "sessions" ? "sessions" : t.icon} size={22} /></button>
    {/each}
    <span class="space"></span>
    {#each rail as b, i (i)}
      {#if !b.sep}<button class:on={b.active} aria-pressed={b.active} title={b.title ?? b.label} aria-label={b.label} disabled={b.disabled} data-rail={b.id} onclick={b.action}><Icon name={b.icon} size={20} /></button>{/if}
    {/each}
  </nav>
  {:else}
  <div class="vtabs" role="tablist" aria-orientation="vertical">
    {#each sideTabs as t (t.id)}
      <button
        class="vtab"
        role="tab"
        aria-selected={app.sideTab === t.id && app.prefs.sidebar}
        class:on={app.sideTab === t.id && app.prefs.sidebar}
        data-sidetab={t.id}
        onclick={() => pick(t.id)}
      >
        <Icon name={t.icon} size={14} />
        <span>{t.label}</span>
      </button>
    {/each}
  </div>
  {/if}

  {#if app.prefs.sidebar}
    <div class="panel" style:width="{app.prefs.sidebarWidth}px">
      <div class="body" class:hide={app.sideTab !== "sessions"}>
        {#if theme.modern}
        <button class="primary new" onclick={() => app.newSession()}><Icon name="plus" size={18} /> {tr("Nouvelle session")}</button>
        <form class="quick" onsubmit={find}>
          <Icon name="search" size={16} />
          <input bind:value={filter} placeholder={tr("Filtrer ou se connecter…")} title={tr("Filtre les sessions ; Entrée ouvre la première, ou se connecte à utilisateur@serveur")} spellcheck="false" aria-label={tr("Filtrer ou se connecter…")} onkeydown={(e) => e.key === "Escape" && (filter = "")} data-quick />
        </form>
        {:else}
        <form class="quick" onsubmit={doQuick}>
          <Icon name="search" size={15} />
          <input bind:value={quick} placeholder={tr("Connexion rapide…")} spellcheck="false" aria-label={tr("Connexion rapide")} data-quick />
        </form>
        <div class="minibar">
          <button title={tr("Nouvelle session")} onclick={() => app.newSession()}><Icon name="session" size={16} /></button>
          <button title={tr("Nouveau dossier")} onclick={() => app.newFolder("")}><Icon name="newfolder" size={16} /></button>
          <button title={tr("Terminal local")} onclick={() => app.startLocalTerminal()}><Icon name="terminal" size={16} /></button>
          <button title={tr("Recharger la liste")} onclick={() => app.reload()}><Icon name="refresh" size={16} /></button>
          <input class="filter" bind:value={filter} placeholder={tr("Filtrer")} aria-label={tr("Filtrer les sessions")} />
        </div>
        {/if}
        <div class="scroll"><SessionTree {filter} /></div>
      </div>

      <div class="body" class:hide={app.sideTab !== "tools"}>
        <div class="scroll">
          {#each tools as g (g.group)}
            <div class="group">{g.group}</div>
            {#each g.items as it (it.label)}
              <button
                class="tool"
                disabled={!it.action}
                title={it.action ? (it.title ?? it.label) : tr("{name} — prochaine étape", { name: it.label })}
                onclick={it.action}
              >
                <Icon name={it.icon} size={18} />
                <span>{it.label}</span>
              </button>
            {/each}
          {/each}
        </div>
      </div>

      <div class="body" class:hide={app.sideTab !== "macros"}>
        <div class="minibar">
          {#if app.recording}
            <button class="rec on" title={tr("Arrêter l'enregistrement")} data-macro-stop onclick={() => app.stopRecording()}>
              <Icon name="stop" size={16} /> <span>{tr("Arrêter")}</span>
            </button>
            <span class="recinfo">● {tr("{n} frappe(s)", { n: app.recording.steps.length })}</span>
          {:else}
            <button class="rec" title={tr("Enregistrer les frappes du terminal actif")} data-macro-record onclick={() => app.startRecording()}>
              <Icon name="record" size={16} /> <span>{tr("Enregistrer")}</span>
            </button>
          {/if}
        </div>
        <div class="scroll">
          {#each app.store.macros as m (m.id)}
            <div class="macro" data-macro={m.name}>
              <button class="play" title={app.multiExec ? tr("Rejouer dans les terminaux MultiExec") : tr("Rejouer dans le terminal actif")} aria-label={tr("Rejouer")} disabled={app.playing} onclick={() => app.playMacro(m)}>
                <Icon name="play" size={14} />
              </button>
              <span class="mname" title={tr("{n} étape(s)", { n: m.steps.length })}>{m.name}</span>
              <button class="mini" title={tr("Renommer")} aria-label={tr("Renommer")} onclick={() => app.renameMacro(m)}><Icon name="edit" size={13} /></button>
              <button class="mini" title={tr("Supprimer")} aria-label={tr("Supprimer")} onclick={() => app.deleteMacro(m)}><Icon name="trash" size={13} /></button>
            </div>
          {:else}
            <p class="muted pad">
              {tr("Aucune macro. Clique sur « Enregistrer », tape tes commandes dans le terminal actif, puis « Arrêter ». La macro pourra être rejouée dans le terminal actif, ou dans tous les terminaux en mode MultiExec.")}
            </p>
          {/each}
        </div>
      </div>

      <div class="body" class:hide={app.sideTab !== "sftp"}>
        {#each app.tabs as t (t.key)}
          {#if t.connId && t.state === "open" && t.session.kind === "ssh" && t.session.sftp_enabled}
            <div class="fill" class:hide={t.key !== app.activeKey}>
              <SftpPanel
                connId={t.connId}
                visible={app.sideTab === "sftp" && t.key === app.activeKey}
                askText={app.askText}
                confirm={app.confirm}
                onseparate={() => app.openSeparateSftp(t)}
                source={`${t.session.username ? t.session.username + "@" : ""}${t.session.host}`}
                follow
              />
            </div>
          {/if}
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .sidebar {
    display: flex;
    min-height: 0;
    height: 100%;
    background: var(--panel);
  }
  .rail {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 60px;
    flex: 0 0 auto;
    padding: 10px 0;
    box-sizing: border-box;
    overflow: hidden auto;
    scrollbar-width: none;
  }
  .rail button {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 42px;
    height: 42px;
    padding: 0;
    border: none;
    border-radius: 12px;
    background: none;
    color: var(--muted);
  }
  .rail button:hover:not(:disabled) {
    background: var(--hover);
    color: var(--text);
  }
  .rail button.on {
    background: var(--selected);
    color: var(--accent);
  }
  .rail button:disabled {
    opacity: 0.45;
  }
  .rail .add {
    background: var(--accent);
    color: var(--accent-text);
    margin-bottom: 6px;
  }
  .rail .add:hover {
    background: color-mix(in srgb, var(--accent) 88%, var(--text));
    color: var(--accent-text);
  }
  .rail .logo {
    margin-bottom: 6px;
  }
  .space {
    flex: 1;
  }
  .new {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    margin: 14px 12px 6px;
    padding: 9px 14px;
    font-weight: 600;
    flex: 0 0 auto;
  }
  .vtabs {
    display: flex;
    flex-direction: column;
    width: 24px;
    background: var(--chrome);
    border-right: 1px solid var(--chrome-border);
    padding-top: 2px;
  }
  .vtab {
    writing-mode: vertical-rl;
    transform: rotate(180deg);
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 0;
    margin: 1px 0;
    border: 1px solid transparent;
    border-radius: 0;
    background: none;
    color: var(--text);
    font-size: 12px;
    width: 23px;
  }
  .vtab :global(svg) {
    transform: rotate(90deg);
  }
  .vtab:hover {
    background: var(--hover);
  }
  .vtab.on {
    background: var(--panel);
    border-color: var(--chrome-border);
    border-left-color: var(--panel);
    font-weight: 600;
    box-shadow: inset -3px 0 0 var(--accent);
  }
  .panel {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .body {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .fill {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .quick {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 4px;
    padding: 0 6px;
    border: 1px solid var(--chrome-border-dark);
    background: var(--input-bg);
  }
  .quick input {
    flex: 1;
    border: none;
    outline: none;
    background: none;
    padding: 4px 0;
  }
  .minibar {
    display: flex;
    align-items: center;
    gap: 1px;
    padding: 0 4px 3px;
    border-bottom: 1px solid var(--chrome-border);
  }
  .minibar button {
    padding: 2px 3px;
    border: 1px solid transparent;
    border-radius: 2px;
    background: none;
    display: flex;
  }
  .minibar button:hover {
    background: var(--hover);
    border-color: var(--hover-border);
  }
  .filter {
    flex: 1;
    margin-left: 4px;
    min-width: 40px;
    padding: 2px 5px;
    font-size: 12px;
  }
  .scroll {
    flex: 1;
    overflow: auto;
    min-height: 0;
  }
  .group {
    font-weight: 600;
    padding: 8px 8px 3px;
    color: var(--brand);
    border-bottom: 1px solid var(--chrome-border);
    margin-bottom: 2px;
  }
  .tool {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 3px 10px;
    border: 1px solid transparent;
    border-radius: 0;
    background: none;
    text-align: left;
  }
  .tool:hover:not(:disabled) {
    background: var(--hover);
    border-color: var(--hover-border);
  }
  .tool:disabled {
    color: var(--text-disabled);
    cursor: default;
  }
  .tool:disabled :global(svg) {
    opacity: 0.5;
  }
  .pad {
    padding: 12px;
  }
  .minibar .rec {
    gap: 4px;
    padding: 2px 6px;
    margin-top: 4px;
  }
  .rec.on {
    color: var(--danger);
  }
  .recinfo {
    color: var(--danger);
    font-size: 12px;
    margin-left: 6px;
    margin-top: 4px;
  }
  .macro {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 2px 6px;
  }
  .macro:hover {
    background: var(--hover);
  }
  .mname {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .macro button {
    padding: 2px 4px;
    border-color: transparent;
    background: none;
  }
  .macro .play {
    color: var(--ok);
  }
</style>
