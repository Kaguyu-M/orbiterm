<script lang="ts">
  // Remote file browser for one SSH connection (SFTP channel of that connection).
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { api, asApiError, formatSize, remoteJoin, remoteParent, type Entry } from "./api";
  import { doneText, newMeter, percent, runningText, update, type Meter } from "./transfer";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import { app } from "./app.svelte";
  import { clipWrite } from "./clipboard";
  import type { MenuItem } from "./MenuBar.svelte";
  import { clickSelect, countLabel } from "./selection";

  let {
    connId,
    visible,
    askText,
    confirm,
    wide = false,
    onseparate,
    source = "",
    follow = false,
    localDir,
    onlocalchange,
    onitemdrag,
    dropActive = false,
  }: {
    connId: string;
    visible: boolean;
    /** full-tab layout with columns (SFTP / FTP sessions) */
    wide?: boolean;
    askText: (title: string, initial: string) => Promise<string | null>;
    confirm: (message: string) => Promise<boolean>;
    /** opens the same server in a separate, saved SFTP session */
    onseparate?: () => void;
    /** "user@host", shown by the editor tabs of remote files */
    source?: string;
    /** browser of an SSH terminal: can follow the folder of its shell */
    follow?: boolean;
    /** folder shown by the local explorer next to this one: downloads go there without asking */
    localDir?: () => string | null;
    /** a download changed the local folder */
    onlocalchange?: () => void;
    /** start of a drag towards the local explorer */
    onitemdrag?: (ev: PointerEvent, items: Entry[]) => void;
    /** a local file is being dragged over this pane */
    dropActive?: boolean;
  } = $props();

  let path = $state("");
  let pathInput = $state("");
  let entries: Entry[] = $state([]);
  let showHidden = $state(false);
  let selected: string | null = $state(null);
  let loading = $state(false);
  let error = $state("");
  let dropHover = $state(false);
  let panel: HTMLDivElement;

  // meter: bytes, speed and time left (transfer.ts); summary: shown once finished
  type Transfer = { id: string; label: string; meter: Meter; state: "run" | "ok" | "err"; msg?: string; summary?: string };
  let transfers: Transfer[] = $state([]);

  /** every selected path (`selected` is the row a Shift+click extends from) */
  let multi: string[] = $state([]);
  const shown = $derived(entries.filter((e) => showHidden || !e.name.startsWith(".")));
  const picked = $derived(shown.filter((e) => multi.includes(e.path)));
  /** the selection when it is a single entry (edit, rename…) */
  const selectedEntry = $derived(picked.length === 1 ? picked[0] : null);
  function pick(ev: MouseEvent, e: Entry) {
    const s = clickSelect(shown.map((x) => x.path), { ids: multi, anchor: selected }, e.path, ev);
    multi = s.ids;
    selected = s.anchor;
  }
  function selectOnly(p: string | null) {
    selected = p;
    multi = p ? [p] : [];
  }
  /** entries an action started on `e` applies to: the whole selection when `e` is part of it */
  const group = (e: Entry) => (picked.length > 1 && multi.includes(e.path) ? picked : [e]);

  async function load(p: string) {
    loading = true;
    error = "";
    try {
      entries = await api.sftpList(connId, p);
      path = p;
      pathInput = p;
      selectOnly(null);
    } catch (e) {
      error = asApiError(e).message;
    } finally {
      loading = false;
    }
  }

  let scpMode = $state(false);
  async function init() {
    try {
      await load(await api.sftpHome(connId));
      scpMode = (await api.sftpMode(connId).catch(() => "sftp")) === "scp";
    } catch (e) {
      error = asApiError(e).message;
    }
  }

  let initialized = false;
  $effect(() => {
    if (visible && connId && !initialized) {
      initialized = true;
      init();
    }
  });

  // Follows the current folder of the terminal's shell (polled while shown).
  let followNote = $state("");
  $effect(() => {
    if (!follow || !visible || !app.prefs.sftpFollow || !connId) return;
    let stop = false;
    let misses = 0;
    let last = "";
    const tick = async () => {
      if (stop) return;
      try {
        const cwd = await api.sshCwd(connId);
        if (cwd === null) {
          if (++misses === 2) followNote = "Ce serveur ne permet pas de suivre le dossier du terminal.";
        } else {
          misses = 0;
          followNote = "";
          // only when the shell moved: the user may browse elsewhere meanwhile
          if (cwd !== last && cwd !== path && !loading) await load(cwd);
          last = cwd;
        }
      } catch {
        /* connection closing */
      }
      if (!stop && misses < 4) setTimeout(tick, 1500);
    };
    tick();
    return () => {
      stop = true;
    };
  });

  function toggleFollow() {
    app.prefs.sftpFollow = !app.prefs.sftpFollow;
    app.savePrefs();
    followNote = "";
  }

  const EDIT_MAX = 20 * 1024 * 1024;
  function edit(e: Entry) {
    if (e.kind === "dir") return;
    if (e.size > EDIT_MAX) {
      error = `« ${e.name} » est trop volumineux pour l'éditeur (20 Mo au plus) : utilise Télécharger.`;
      return;
    }
    app.openEditor(e.path, connId, source);
  }

  function fmtDate(t: number) {
    return t ? new Date(t * 1000).toLocaleString() : "";
  }

  function newTransfer(label: string): Transfer {
    const t: Transfer = { id: crypto.randomUUID(), label, meter: newMeter(performance.now()), state: "run" };
    transfers = [t, ...transfers].slice(0, 20);
    return transfers[0];
  }

  function finish(t: Transfer) {
    t.state = "ok";
    t.summary = doneText(t.meter, performance.now());
  }

  /** Automated GUI tests replace the native folder / file pickers: window.__orbitermSftpPick = { dir, files, folder }. */
  type Pick = { dir?: string; files?: string[]; folder?: string };
  const testPick = () => (window as unknown as { __orbitermSftpPick?: Pick }).__orbitermSftpPick;

  export async function download(what: Entry | Entry[]) {
    const items = Array.isArray(what) ? what : [what];
    if (!items.length) return;
    const dir = testPick()?.dir ?? localDir?.() ?? (await open({ directory: true, title: "Télécharger dans…" }));
    if (typeof dir !== "string") return;
    const merge = mergeAsker(items.length > 1);
    for (const e of items) await downloadOne(e, dir, merge);
  }

  /** Asks once per transfer batch whether folders already at the destination are merged
   *  (files already there replaced, the others kept), as FileZilla or MobaXterm do. */
  function mergeAsker(many = false) {
    let answer: boolean | undefined;
    return async (what: string) =>
      (answer ??= await confirm(
        `${what} existe déjà. Fusionner les dossiers et remplacer les fichiers déjà présents${many ? " (pour toute cette sélection)" : ""} ?`,
      ));
  }
  type Merge = ReturnType<typeof mergeAsker>;

  /** Runs a folder transfer; when the folder is already there, asks to merge and runs it again. */
  async function withMerge<T>(run: (replace: boolean) => Promise<T>, name: string, merge: Merge): Promise<T | null> {
    try {
      return await run(false);
    } catch (err) {
      if (asApiError(err).kind !== "exists") throw err;
      if (!(await merge(`« ${name} »`))) return null;
      return await run(true);
    }
  }

  async function downloadOne(e: Entry, dir: string, merge: Merge = mergeAsker()) {
    const t = newTransfer(`⬇ ${e.name}${e.kind === "dir" ? "/" : ""}`);
    try {
      if (e.kind === "dir") {
        const r = await withMerge((replace) => api.sftpDownloadDir(connId, e.path, dir, t.id, replace), e.name, merge);
        if (!r) {
          t.state = "err";
          t.msg = "annulé : le dossier existe déjà sur ce poste";
          return;
        }
        t.msg = `${r.files} fichier(s), ${formatSize(r.bytes)}${r.skipped ? ` — ${r.skipped} lien(s) ignoré(s)` : ""}`;
      } else await api.sftpDownload(connId, e.path, dir, t.id);
      finish(t);
      onlocalchange?.();
    } catch (err) {
      t.state = "err";
      t.msg = asApiError(err).message;
    }
  }

  export async function uploadFiles(files: string[]) {
    const target = path;
    const merge = mergeAsker(files.length > 1);
    for (const f of files) {
      const name = f.split(/[\\/]/).pop() ?? f;
      const isDir = (await api.localKind(f).catch(() => "file")) === "dir";
      const t = newTransfer(`⬆ ${name}${isDir ? "/" : ""}`);
      try {
        if (isDir) {
          const r = await withMerge((replace) => api.sftpUploadDir(connId, f, target, t.id, replace), name, merge);
          if (!r) {
            t.state = "err";
            t.msg = "annulé : le dossier existe déjà sur le serveur";
            continue;
          }
          t.msg = `${r.files} fichier(s), ${formatSize(r.bytes)}${r.skipped ? ` — ${r.skipped} élément(s) ignoré(s)` : ""}`;
        } else await api.sftpUpload(connId, f, target, t.id);
        finish(t);
      } catch (err) {
        t.state = "err";
        t.msg = asApiError(err).message;
      }
    }
    if (target === path) load(path);
  }

  async function pickUpload() {
    const files = testPick()?.files ?? (await open({ multiple: true, directory: false, title: "Fichiers à envoyer" }));
    if (!files) return;
    await uploadFiles(Array.isArray(files) ? files : [files]);
  }

  async function pickUploadDir() {
    const dir = testPick()?.folder ?? (await open({ directory: true, title: "Dossier à envoyer" }));
    if (typeof dir === "string") await uploadFiles([dir]);
  }

  async function newFile() {
    const name = await askText("Nouveau fichier", "");
    if (!name) return;
    try {
      await api.sftpTouch(connId, remoteJoin(path, name));
      await load(path);
      selectOnly(remoteJoin(path, name));
    } catch (e) {
      error = asApiError(e).message;
    }
  }

  // ---- "Open with the default program": the file is sent back each time it is saved
  async function openExternal(e: Entry) {
    try {
      await api.sftpOpenExternal(connId, e.path);
      app.info(`« ${e.name} » est ouvert avec le programme associé : chaque enregistrement est renvoyé au serveur tant que l'onglet reste ouvert.`);
    } catch (err) {
      error = asApiError(err).message;
    }
  }

  // ---- permissions (chmod)
  const PERM_BITS: Array<[string, number]> = [
    ["Lecture", 4],
    ["Écriture", 2],
    ["Exécution", 1],
  ];
  const WHO: Array<[string, number]> = [
    ["Propriétaire", 6],
    ["Groupe", 3],
    ["Autres", 0],
  ];
  let perm: { entry: Entry; mode: number } | null = $state(null);
  let permText = $state("");
  function modeOf(perms: string): number {
    // "rwxr-xr-x" (an optional type letter first)
    const p = perms.length === 10 ? perms.slice(1) : perms;
    let m = 0;
    for (let i = 0; i < 9 && i < p.length; i++) if (p[i] !== "-") m |= 1 << (8 - i);
    return m;
  }
  function editPerms(e: Entry) {
    perm = { entry: e, mode: modeOf(e.perms) };
    permText = perm.mode.toString(8).padStart(3, "0");
  }
  function toggleBit(bit: number) {
    if (!perm) return;
    perm.mode ^= bit;
    permText = perm.mode.toString(8).padStart(3, "0");
  }
  function setOctal(v: string) {
    permText = v;
    if (perm && /^[0-7]{3,4}$/.test(v)) perm.mode = parseInt(v, 8) & 0o777;
  }
  async function applyPerms() {
    if (!perm) return;
    const { entry, mode } = perm;
    perm = null;
    try {
      await api.sftpChmod(connId, entry.path, mode);
      load(path);
    } catch (err) {
      error = asApiError(err).message;
    }
  }

  // ---- context menu (MobaXterm-like)
  function menu(ev: MouseEvent, e: Entry | null) {
    ev.preventDefault();
    ev.stopPropagation();
    if (e && !multi.includes(e.path)) selectOnly(e.path);
    const isFile = !!e && e.kind !== "dir";
    const items: MenuItem[] = [];
    if (e && picked.length > 1) {
      const all = picked;
      const n = countLabel(all.map((x) => x.name));
      items.push(
        { label: `Télécharger ${n}` + (localDir?.() ? " dans le dossier local affiché" : "…"), icon: "download", action: () => download(all) },
        { label: `Supprimer ${n}`, icon: "trash", shortcut: "Suppr", action: () => remove(all) },
        { sep: true },
      );
    } else if (e) {
      items.push(
        { label: e.kind === "dir" ? "Ouvrir" : "Modifier dans l'éditeur", icon: e.kind === "dir" ? "folder" : "edit", action: () => activate(e) },
        { label: "Ouvrir avec le programme par défaut", icon: "file", disabled: !isFile, action: () => openExternal(e) },
        { label: (e.kind === "dir" ? "Télécharger le dossier" : "Télécharger") + (localDir?.() ? " dans le dossier local affiché" : "…"), icon: "download", action: () => download(e) },
        { sep: true },
        { label: "Renommer", icon: "edit", shortcut: "F2", action: () => rename(e) },
        { label: "Supprimer", icon: "trash", shortcut: "Suppr", action: () => remove(e) },
        { label: "Droits d'accès…", icon: "lock", disabled: !e.perms, action: () => editPerms(e) },
        { label: "Copier le chemin", icon: "copy", action: () => clipWrite(e.path) },
        { sep: true },
      );
    }
    items.push(
      { label: "Nouveau fichier…", icon: "file", action: newFile },
      { label: "Nouveau dossier…", icon: "newfolder", action: mkdir },
      { label: "Envoyer des fichiers…", icon: "upload", action: pickUpload },
      { label: "Envoyer un dossier…", icon: "upload", action: pickUploadDir },
      { sep: true },
      { label: "Copier le chemin du dossier", icon: "copy", action: () => clipWrite(path) },
      { label: "Rafraîchir", icon: "refresh", action: () => load(path) },
    );
    app.ctx = { x: ev.clientX, y: ev.clientY, items };
  }

  async function mkdir() {
    const name = await askText("Nouveau dossier", "");
    if (!name) return;
    try {
      await api.sftpMkdir(connId, remoteJoin(path, name));
      load(path);
    } catch (e) {
      error = asApiError(e).message;
    }
  }

  async function rename(e: Entry) {
    const name = await askText(`Renommer « ${e.name} »`, e.name);
    if (!name || name === e.name) return;
    try {
      await api.sftpRename(connId, e.path, remoteJoin(path, name));
      load(path);
    } catch (err) {
      error = asApiError(err).message;
    }
  }

  async function remove(what: Entry | Entry[]) {
    const items = Array.isArray(what) ? what : [what];
    if (!items.length) return;
    const e = items[0];
    const dirs = items.filter((x) => x.kind === "dir").length;
    const label =
      items.length > 1
        ? `${items.length} éléments${dirs ? ` (dont ${dirs} dossier(s) avec tout leur contenu)` : ""}`
        : e.kind === "dir"
          ? `le dossier « ${e.name} » et tout son contenu`
          : `« ${e.name} »`;
    if (!(await confirm(`Supprimer définitivement ${label} ?`))) return;
    try {
      for (const x of items) await api.sftpRemove(connId, x.path);
    } catch (err) {
      error = asApiError(err).message;
    }
    load(path);
  }

  async function activate(e: Entry) {
    if (e.kind === "dir") load(e.path);
    else if (e.kind === "link") {
      // FTP cannot tell where a link points: try it as a folder first
      try {
        await api.sftpList(connId, e.path);
        load(e.path);
      } catch {
        edit(e);
      }
    } else edit(e);
  }

  onMount(() => {
    const unsubs: Array<() => void> = [];
    listen<{ transfer_id: string; done: number; total: number }>("transfer-progress", (ev) => {
      const t = transfers.find((x) => x.id === ev.payload.transfer_id);
      if (t) update(t.meter, ev.payload.done, ev.payload.total, performance.now());
    }).then((u) => unsubs.push(u));
    listen<{ conn_id: string; remote: string; ok: boolean; message: string }>("external-saved", (ev) => {
      if (ev.payload.conn_id !== connId) return;
      const name = ev.payload.remote.split("/").pop();
      if (ev.payload.ok) app.info(`« ${name} » enregistré sur le serveur.`);
      else app.alert(`Renvoi de « ${name} » impossible : ${ev.payload.message}`);
      if (ev.payload.ok) load(path);
    }).then((u) => unsubs.push(u));

    // Drag & drop of local files onto the panel = upload into the current folder.
    getCurrentWebview()
      .onDragDropEvent((ev) => {
        if (!visible) return;
        const p = ev.payload;
        const r = panel?.getBoundingClientRect();
        const inside = (pos: { x: number; y: number }) => {
          const ratio = window.devicePixelRatio || 1;
          const x = pos.x / ratio;
          const y = pos.y / ratio;
          return !!r && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
        };
        if (p.type === "over" || p.type === "enter") dropHover = inside(p.position);
        else if (p.type === "leave") dropHover = false;
        else if (p.type === "drop") {
          dropHover = false;
          if (inside(p.position) && p.paths.length) uploadFiles(p.paths);
        }
      })
      .then((u) => unsubs.push(u));
    return () => unsubs.forEach((u) => u());
  });
</script>

<div class="sftp" class:drop={dropHover || dropActive} class:wide bind:this={panel}>
  <div class="toolbar">
    <button title="Dossier parent" aria-label="Dossier parent" onclick={() => load(remoteParent(path))}><Icon name="up" size={16} /></button>
    <button title="Dossier personnel" aria-label="Dossier personnel" onclick={init}><Icon name="home" size={16} /></button>
    <button title="Rafraîchir" aria-label="Rafraîchir" onclick={() => load(path)}><Icon name="refresh" size={16} /></button>
    <button title="Nouveau fichier" aria-label="Nouveau fichier" onclick={newFile}><Icon name="file" size={16} /></button>
    <button title="Nouveau dossier" aria-label="Nouveau dossier" onclick={mkdir}><Icon name="newfolder" size={16} /></button>
    <button title="Envoyer des fichiers dans ce dossier" aria-label="Envoyer des fichiers" onclick={pickUpload}><Icon name="upload" size={16} /></button>
    <button title="Modifier le fichier sélectionné dans l'éditeur (double-clic)" aria-label="Modifier" disabled={!selectedEntry || selectedEntry.kind === "dir"} onclick={() => selectedEntry && edit(selectedEntry)}><Icon name="edit" size={16} /></button>
    <button title="Télécharger la sélection (fichier ou dossier)" aria-label="Télécharger" disabled={!picked.length} onclick={() => download(picked)}><Icon name="download" size={16} /></button>
    <button title="Supprimer la sélection" aria-label="Supprimer" disabled={!picked.length} onclick={() => remove(picked)}><Icon name="trash" size={16} /></button>
    {#if onseparate}
      <button title="Ouvrir dans une session SFTP séparée (enregistrée, mot de passe mémorisé)" aria-label="Session SFTP séparée" data-sftp-separate onclick={onseparate}><Icon name="sftp" size={16} /></button>
    {/if}
    {#if follow}
      <button class="follow" class:on={app.prefs.sftpFollow} title="Suivre le dossier du terminal" aria-label="Suivre le dossier du terminal" aria-pressed={app.prefs.sftpFollow} onclick={toggleFollow}><Icon name="link" size={16} /></button>
    {/if}
    <label class="hidden-toggle" title="Afficher les fichiers cachés">
      <input type="checkbox" bind:checked={showHidden} /> .*
    </label>
  </div>
  <form onsubmit={(e) => { e.preventDefault(); load(pathInput); }}>
    <input class="path" bind:value={pathInput} spellcheck="false" />
  </form>

  {#if error}<div class="error">{error}</div>{/if}
  {#if scpMode}<div class="note" data-scp>Mode SCP : ce serveur ne propose pas SFTP (commandes du shell et transferts SCP).</div>{/if}
  {#if followNote && app.prefs.sftpFollow}<div class="note">{followNote}</div>{/if}

  {#if wide}
    <div class="cols"><span></span><span>Nom</span><span class="r">Taille</span><span class="dt">Modifié</span><span class="pm">Droits</span><span class="acts"></span></div>
  {/if}
  <div class="list" class:loading role="presentation" oncontextmenu={(ev) => menu(ev, null)}>
    {#each shown as e (e.path)}
      <div
        class="item"
        class:sel={multi.includes(e.path)}
        role="button"
        tabindex="0"
        aria-pressed={multi.includes(e.path)}
        onclick={(ev) => pick(ev, e)}
        ondblclick={() => activate(e)}
        oncontextmenu={(ev) => menu(ev, e)}
        onpointerdown={(ev) => onitemdrag?.(ev, group(e))}
        data-sftp-entry={e.name}
        onkeydown={(k) => {
          if (k.key === "Enter") activate(e);
          if (k.key === "Delete") remove(group(e));
          if (k.key === "F2") rename(e);
          if ((k.ctrlKey || k.metaKey) && k.key.toLowerCase() === "a") {
            k.preventDefault();
            multi = shown.map((x) => x.path);
          }
        }}
        title="{e.perms}  {fmtDate(e.mtime)}"
      >
        <Icon name={e.kind === "dir" ? "folder" : e.kind === "link" ? "link" : "file"} size={16} />
        <span class="nm">{e.name}</span>
        <span class="sz">{e.kind === "dir" ? "" : formatSize(e.size)}</span>
        {#if wide}<span class="dt">{fmtDate(e.mtime)}</span><span class="pm">{e.perms}</span>{/if}
        <span class="acts">
          {#if e.kind !== "dir"}<button title="Modifier dans l'éditeur" onclick={(ev) => { ev.stopPropagation(); edit(e); }}>✎</button><button title="Télécharger" onclick={(ev) => { ev.stopPropagation(); download(e); }}>⬇</button>{/if}
          <button title="Renommer (F2)" onclick={(ev) => { ev.stopPropagation(); rename(e); }}>Aa</button>
          <button title="Supprimer (Suppr)" onclick={(ev) => { ev.stopPropagation(); remove(e); }}>✕</button>
        </span>
      </div>
    {:else}
      {#if !loading && !error}<p class="muted">Dossier vide</p>{/if}
    {/each}
  </div>

  {#if transfers.length}
    <div class="transfers">
      {#each transfers.slice(0, 4) as t (t.id)}
        <div class="tr" class:err={t.state === "err"} title={t.msg ?? ""} data-transfer={t.state}>
          <div class="trow">
            <span class="tl">{t.label}</span>
            {#if t.state === "run"}
              <span class="pct">{percent(t.meter)} %</span>
            {:else if t.state === "ok"}
              <span class="ok">✓</span>
            {:else}
              <span>✗</span>
            {/if}
          </div>
          {#if t.state === "run"}
            <progress max={t.meter.total || 1} value={t.meter.done}></progress>
            <div class="tstat" data-transfer-stats>{runningText(t.meter)}</div>
          {:else if t.state === "ok" && t.summary}
            <div class="tstat">{t.summary}{t.msg ? ` — ${t.msg}` : ""}</div>
          {:else if t.state === "err" && t.msg}
            <div class="tstat">{t.msg}</div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
  {#if picked.length > 1}<div class="count" data-sftp-count>{picked.length} éléments sélectionnés</div>{/if}
  <div class="hint">{localDir?.() ? "Glisse un fichier vers le volet local pour le télécharger — les fichiers glissés ici sont envoyés" : "Glisse des fichiers ici pour les envoyer"}</div>
</div>

{#if perm}
  <Modal title={`Droits d'accès — ${perm.entry.name}`} onclose={() => (perm = null)} width="420px">
    <table class="perm" data-perm>
      <thead><tr><th></th>{#each PERM_BITS as [l] (l)}<th>{l}</th>{/each}</tr></thead>
      <tbody>
        {#each WHO as [who, shift] (who)}
          <tr>
            <td>{who}</td>
            {#each PERM_BITS as [l, b] (l)}
              <td><input type="checkbox" aria-label="{who} : {l}" checked={(perm.mode & (b << shift)) !== 0} onchange={() => toggleBit(b << shift)} /></td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
    <div class="octal">
      <label for="perm-oct">Valeur octale</label>
      <input id="perm-oct" value={permText} oninput={(e) => setOctal(e.currentTarget.value)} maxlength="4" spellcheck="false" />
      <span class="muted">{perm.entry.perms}</span>
    </div>
    {#snippet actions()}
      <button class="primary dlg" onclick={applyPerms} disabled={!/^[0-7]{3,4}$/.test(permText)} data-perm-apply>Appliquer</button>
      <button class="dlg" onclick={() => (perm = null)}>Annuler</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .sftp {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    font-size: 12.5px;
    border: 2px solid transparent;
  }
  .sftp.drop {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 8%, transparent);
  }
  .note {
    padding: 4px 8px;
    color: var(--muted);
    font-size: 11.5px;
  }
  .toolbar button.follow.on {
    background: var(--selected);
    border-color: var(--hover-border);
  }
  .toolbar {
    display: flex;
    gap: 4px;
    padding: 6px;
    align-items: center;
  }
  .toolbar {
    border-bottom: 1px solid var(--border);
    gap: 1px;
    padding: 3px 4px;
  }
  .toolbar button {
    padding: 2px 3px;
    border-color: transparent;
    background: none;
  }
  .toolbar button:disabled :global(svg) {
    opacity: 0.4;
  }
  .hidden-toggle {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 3px;
    color: var(--muted);
  }
  .path {
    width: calc(100% - 8px);
    box-sizing: border-box;
    margin: 4px;
    font-family: var(--mono);
    font-size: 12px;
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .list.loading {
    opacity: 0.5;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 1px 6px;
    height: 20px;
    cursor: default;
  }
  .item:hover {
    background: var(--hover);
  }
  .item.sel {
    background: var(--selected);
  }
  .nm {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sz {
    color: var(--muted);
    font-size: 11px;
  }
  .acts {
    display: none;
  }
  .item:hover .acts {
    display: flex;
  }
  .acts button {
    padding: 0 4px;
    border: none;
    background: none;
    color: var(--muted);
    font-size: 11px;
  }
  .acts button:hover {
    color: var(--fg);
  }
  .wide {
    position: absolute;
    inset: 0;
    background: var(--panel);
    font-size: 13px;
    container-type: inline-size;
  }
  .wide .list {
    overflow-x: hidden;
  }
  .cols .dt,
  .cols .pm {
    color: inherit;
    font: inherit;
  }
  /* narrow pane (local explorer shown next to it): drop the columns that matter least */
  @container (max-width: 700px) {
    .cols,
    .wide .item {
      grid-template-columns: 18px minmax(120px, 1fr) 80px 150px;
    }
    .wide .pm,
    .wide .acts {
      display: none;
    }
  }
  @container (max-width: 430px) {
    .cols,
    .wide .item {
      grid-template-columns: 18px minmax(100px, 1fr) 70px;
    }
    .wide .dt {
      display: none;
    }
  }
  .cols,
  .wide .item {
    display: grid;
    grid-template-columns: 18px minmax(160px, 1fr) 90px 170px 90px 70px;
    gap: 8px;
  }
  .cols {
    padding: 3px 8px;
    color: var(--muted);
    background: var(--chrome);
    border-bottom: 1px solid var(--chrome-border);
  }
  .wide .item {
    user-select: none;
    height: 22px;
    padding: 1px 8px;
    align-items: center;
  }
  .wide .sz,
  .r {
    text-align: right;
  }
  .dt,
  .pm {
    color: var(--muted);
    font-size: 12px;
  }
  .pm {
    font-family: var(--mono);
  }
  .wide .acts {
    display: flex;
    visibility: hidden;
  }
  .wide .item:hover .acts {
    visibility: visible;
  }
  .error {
    color: var(--danger);
    padding: 4px 8px;
  }
  .muted {
    color: var(--muted);
    padding: 8px;
  }
  .transfers {
    border-top: 1px solid var(--border);
    padding: 4px 8px;
  }
  .tr {
    padding: 2px 0;
  }
  .trow {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .pct {
    font-variant-numeric: tabular-nums;
    font-size: 11.5px;
  }
  .tstat {
    color: var(--muted);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tr.err {
    color: var(--danger);
  }
  .tl {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tr progress {
    display: block;
    width: 100%;
    height: 6px;
  }
  .ok {
    color: var(--ok);
  }
  .count {
    padding: 2px 8px;
    color: var(--muted);
    font-size: 11.5px;
    border-top: 1px solid var(--border);
  }
  .hint {
    color: var(--muted);
    font-size: 11px;
    padding: 4px 8px 6px;
    text-align: center;
  }
  .perm {
    border-collapse: collapse;
    margin: 0 auto 10px;
  }
  .perm th,
  .perm td {
    padding: 4px 10px;
    text-align: center;
  }
  .perm td:first-child {
    text-align: left;
    font-weight: 600;
  }
  .octal {
    display: flex;
    align-items: center;
    gap: 8px;
    justify-content: center;
  }
  .octal input {
    width: 60px;
    font-family: var(--mono, monospace);
  }
</style>
