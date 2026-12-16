<script lang="ts">
  import { systemLang, tr } from "./i18n.svelte";
  import { clipWrite } from "./clipboard";
  import { onMount } from "svelte";
  import Modal from "./Modal.svelte";
  import Icon from "./Icon.svelte";
  import { api, type AgentState } from "./api";
  import { open } from "@tauri-apps/plugin-dialog";
  import { app } from "./app.svelte";
  import { DEFAULT_PREFS, type Prefs } from "./prefs";
  import { UI_THEMES, themeOf } from "./themes";
  import { ANSI_KEYS, BASE_KEYS, fullColors, parseScheme, themeChoices, withAlpha, type CustomTheme } from "./termthemes";
  import { canonical, familyOf, firstName, fontChoices } from "./fonts";
  import { imageUrl } from "./termbg";

  type TabId = "general" | "terminal" | "style" | "ssh" | "x11" | "display";
  const TABS: Array<{ id: TabId; label: string; icon: string }> = [
    { id: "general", label: tr("Général"), icon: "settings" },
    { id: "terminal", label: tr("Terminal"), icon: "terminal" },
    { id: "style", label: tr("Style"), icon: "palette" },
    { id: "ssh", label: "SSH", icon: "ssh" },
    { id: "x11", label: tr("Serveur X"), icon: "xserver" },
    { id: "display", label: tr("Affichage"), icon: "view" },
  ];
  let tab: TabId = $state("general");
  let p: Prefs = $state(structuredClone($state.snapshot(app.prefs)) as Prefs);
  let cfgDir = $state("");

  // ---- style of the terminals: fonts, spacing, colours, background
  const FONTS = fontChoices();
  /** the font list shows the current font even when it is not one of the proposed ones */
  const fontKnown = $derived(FONTS.some((f) => f.family === canonical(p.termFont)));
  let fontOther = $state(false);
  function pickFont(v: string) {
    if (v === "__other") {
      fontOther = true;
      return;
    }
    fontOther = false;
    p.termFont = v;
  }
  const WEIGHTS: Array<[string, string]> = [
    ["300", tr("Fine (300)")],
    ["normal", tr("Normale (400)")],
    ["500", tr("Moyenne (500)")],
    ["600", tr("Demi-gras (600)")],
    ["bold", tr("Gras (700)")],
    ["800", tr("Très gras (800)")],
  ];

  /** custom theme open in the editor (its id) */
  let editingTheme = $state("");
  const edited = $derived(p.customThemes.find((t) => t.id === editingTheme));
  function newThemeId() {
    return "custom:" + Math.random().toString(36).slice(2, 10);
  }
  /** New custom theme, starting from the colours of `base`. */
  function addTheme(base: string, name: string) {
    const t: CustomTheme = { id: newThemeId(), name, colors: fullColors(base, p.customThemes) };
    p.customThemes = [...p.customThemes, t];
    editingTheme = t.id;
    p.termTheme = t.id;
  }
  function removeTheme(id: string) {
    p.customThemes = p.customThemes.filter((t) => t.id !== id);
    if (p.termTheme === id) p.termTheme = "orbiterm";
    if (editingTheme === id) editingTheme = "";
  }
  let importText = $state("");
  let importOpen = $state(false);
  function importTheme() {
    const s = parseScheme(importText);
    if (!s) {
      app.alert(tr("Thème non reconnu : colle un schéma de couleurs JSON (Windows Terminal, ou objet de thème xterm.js)."));
      return;
    }
    const t: CustomTheme = { id: newThemeId(), name: s.name, colors: { ...fullColors("dark"), ...s.colors } };
    p.customThemes = [...p.customThemes, t];
    p.termTheme = t.id;
    editingTheme = t.id;
    importOpen = false;
    importText = "";
  }

  async function pickBackground() {
    // automated GUI tests replace the native dialog (window.__orbitermKeyPick.open)
    const pick = (window as unknown as { __orbitermKeyPick?: { open?: string } }).__orbitermKeyPick?.open;
    const f =
      pick ??
      (await open({
        multiple: false,
        directory: false,
        title: tr("Image de fond des terminaux"),
        filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"] }],
      }));
    if (typeof f !== "string") return;
    try {
      await imageUrl(f);
      p.termBgImage = f;
    } catch (e) {
      app.alert((e as { message?: string })?.message ?? String(e));
    }
  }

  // preview of the style being set
  const preview = $derived(fullColors(p.termTheme, p.customThemes));
  let previewBg = $state("");
  $effect(() => {
    const path = p.termBgImage;
    if (!path) {
      previewBg = "";
      return;
    }
    imageUrl(path).then((u) => (previewBg = u)).catch(() => (previewBg = ""));
  });
  const FITS: Record<string, string> = { cover: "center / cover no-repeat", contain: "center / contain no-repeat", center: "center no-repeat", repeat: "repeat" };
  const previewStyle = $derived.by(() => {
    const cell = previewBg ? withAlpha(preview.background, p.termBgOpacity / 100) : preview.background;
    const back = previewBg ? `linear-gradient(${cell}, ${cell}), url("${previewBg}") ${FITS[p.termBgFit] ?? FITS.cover}, ${preview.background}` : cell;
    const weight = p.termFontWeight === "normal" ? "400" : p.termFontWeight;
    return `background: ${back}; color: ${preview.foreground}; font-family: ${p.termFont}; font-size: ${p.termFontSize}px; line-height: ${p.termLineHeight}; letter-spacing: ${p.termLetterSpacing}px; font-weight: ${weight};`;
  });
  const boldWeight = $derived(p.termFontWeightBold === "bold" ? "700" : p.termFontWeightBold);

  onMount(async () => {
    cfgDir = await api.configPath().catch(() => "");
  });

  // ---- SSH agent (keys are loaded / removed immediately; "at start-up" is saved with the settings)
  let agent: AgentState | null = $state(null);
  async function refreshAgent() {
    agent = await api.agentState().catch(() => null);
  }
  $effect(() => {
    if (tab === "ssh" && !agent) refreshAgent();
  });
  async function addAgentKey() {
    // automated GUI tests replace the native dialog (window.__orbitermKeyPick.open)
    const pick = (window as unknown as { __orbitermKeyPick?: { open?: string } }).__orbitermKeyPick?.open;
    const f = pick ?? (await open({ multiple: false, directory: false, title: tr("Clé privée à charger dans l'agent (OpenSSH ou PuTTY .ppk)") }));
    if (typeof f !== "string") return;
    if (await app.loadAgentKey(f)) {
      if (!p.agentKeys.includes(f)) p.agentKeys = [...p.agentKeys, f];
      await refreshAgent();
    }
  }
  async function removeAgentKey(fp: string, source: string) {
    await api.agentRemove(fp).catch(() => {});
    p.agentKeys = p.agentKeys.filter((k) => k !== source);
    await refreshAgent();
  }
  function toggleStartup(source: string, on: boolean) {
    p.agentKeys = on ? [...p.agentKeys.filter((k) => k !== source), source] : p.agentKeys.filter((k) => k !== source);
  }

  async function pickLogDir() {
    const d = await open({ directory: true, title: tr("Dossier des journaux de session") });
    if (typeof d === "string") p.termLogDir = d;
  }

  function save() {
    Object.assign(app.prefs, $state.snapshot(p));
    app.savePrefs();
    app.showSettings = false;
  }

  // ---- one-click installation of VcXsrv (winget)
  let xInstalling = $state(false);
  let xProgress = $state("");
  async function installX() {
    if (!(await app.confirm(tr("Installer VcXsrv (serveur X libre) avec winget ? Windows demandera une autorisation d'administrateur.")))) return;
    xInstalling = true;
    xProgress = "Lancement de winget…";
    const { listen } = await import("@tauri-apps/api/event");
    const un = await listen<string>("xserver-install", (ev) => (xProgress = ev.payload));
    try {
      app.xserver = await api.xserverInstall();
      xProgress = "";
      app.info(tr("VcXsrv est installé : Orbiterm le démarrera en mode multi-fenêtres."));
    } catch (e) {
      xProgress = "";
      app.alert(e instanceof Error ? e.message : ((e as { message?: string })?.message ?? String(e)));
    } finally {
      un();
      xInstalling = false;
    }
  }

  function openPasswords() {
    app.showSettings = false;
    app.showPasswords = true;
  }

  function reset() {
    // the user's own themes are kept (they are not settings, they are made)
    const keep = { sidebarWidth: p.sidebarWidth, customThemes: p.customThemes };
    p = { ...structuredClone(DEFAULT_PREFS), ...keep };
  }

  /** Applies the default terminal settings to every saved session. */
  async function applyToAll() {
    if (!(await app.confirm(tr("Appliquer la police, la taille, le thème et l'historique à toutes les sessions enregistrées ({n}) ?", { n: app.store.sessions.length })))) return;
    for (const s of app.store.sessions) {
      const copy = structuredClone($state.snapshot(s));
      copy.terminal = { font_family: p.termFont, font_size: p.termFontSize, theme: p.termTheme, scrollback: p.termScrollback };
      await api.sessionSave(copy);
    }
    await app.reload();
    app.info(tr("Réglages du terminal appliqués à toutes les sessions (effet à la prochaine ouverture)."));
  }
</script>

<Modal title={tr("Configuration d'Orbiterm")} onclose={() => (app.showSettings = false)} width="680px">
  <div class="tabs" role="tablist">
    {#each TABS as t (t.id)}
      <button role="tab" class:on={tab === t.id} aria-selected={tab === t.id} data-settab={t.id} onclick={() => (tab = t.id)}>
        <Icon name={t.icon} size={22} />
        <span>{t.label}</span>
      </button>
    {/each}
  </div>

  <div class="panel">
    {#if tab === "general"}
      <fieldset>
        <legend>{tr("Démarrage et fermeture")}</legend>
        <label class="chk"><input type="checkbox" bind:checked={p.confirmQuit} /> {tr("Demander confirmation avant de quitter si des sessions sont ouvertes")}</label>
        <label class="chk"><input type="checkbox" bind:checked={p.closeOnEnd} data-close-on-end /> {tr("Fermer l'onglet et revenir à l'accueil quand on quitte une session (exit, déconnexion)")}</label>
        <label class="chk"><input type="checkbox" bind:checked={p.updateCheck} data-update-check /> {tr("Rechercher les mises à jour au démarrage (rien n'est installé sans votre accord)")}</label>
        <div class="row">
          <button
            onclick={() => {
              app.showSettings = false;
              window.dispatchEvent(new Event("orbiterm-update-check"));
            }}
            data-update-now><Icon name="refresh" size={14} /> {tr("Rechercher les mises à jour maintenant")}</button>
        </div>
        <div class="row">
          <label for="defsh">{tr("Terminal local par défaut")}</label>
          <select id="defsh" bind:value={p.defaultShell}>
            <option value="">({app.shells[0] ? tr("premier détecté : {name}", { name: app.shells[0].label }) : tr("premier détecté")})</option>
            {#each app.shells as sh (sh.id)}<option value={sh.id}>{sh.label}</option>{/each}
          </select>
        </div>
      </fieldset>
      <fieldset>
        <legend>{tr("Mots de passe")}</legend>
        <p class="muted">{tr("Les mots de passe enregistrés sont conservés dans le trousseau du système.")}</p>
        <div class="row">
          <button type="button" onclick={openPasswords} data-open-passwords><Icon name="key" size={14} /> {tr("Gestion des mots de passe…")}</button>
        </div>
      </fieldset>
      <fieldset>
        <legend>{tr("Données")}</legend>
        <div class="row">
          <label for="cfg">{tr("Dossier de configuration")}</label>
          <input id="cfg" readonly value={cfgDir} />
          <button onclick={() => clipWrite(cfgDir)} title={tr("Copier le chemin")}><Icon name="copy" size={14} /></button>
        </div>
        <p class="muted">{tr("Sessions, dossiers, tunnels et macros y sont enregistrés (sessions.toml). Les mots de passe restent dans le trousseau du système.")}</p>
        <button onclick={() => { app.showSettings = false; app.showImport = true; }}><Icon name="download" size={14} /> {tr("Importer des sessions (MobaXterm, PuTTY, OpenSSH)…")}</button>
      </fieldset>
    {:else if tab === "terminal"}
      <fieldset>
        <legend>{tr("Comportement de tous les terminaux")}</legend>
        <label class="chk" title={tr("Logo de la distribution (Ubuntu, Debian, Fedora, Arch, Windows…) et informations du système : version, noyau, processeur, mémoire, disque, adresse IP. Lu par Orbiterm : rien à installer sur le serveur.")}><input type="checkbox" bind:checked={p.termFetch} data-term-fetch /> {tr("Afficher un résumé du système à l'ouverture d'un shell SSH ou local (logo et informations, façon fastfetch)")}</label>
        <div class="row">
          <label for="cs">{tr("Curseur")}</label>
          <select id="cs" bind:value={p.cursorStyle}>
            <option value="block">{tr("Bloc")}</option>
            <option value="underline">{tr("Souligné")}</option>
            <option value="bar">{tr("Barre verticale")}</option>
          </select>
          <label class="chk"><input type="checkbox" bind:checked={p.cursorBlink} /> {tr("Clignotant")}</label>
        </div>
        <label class="chk"><input type="checkbox" bind:checked={p.copyOnSelect} /> {tr("Copier automatiquement le texte sélectionné")}</label>
        <label class="chk"><input type="checkbox" bind:checked={p.rightClickPaste} /> {tr("Coller avec le clic droit")}</label>
        <label class="chk"><input type="checkbox" bind:checked={p.visualBell} /> {tr("Sonnerie visuelle (le terminal clignote)")}</label>
        <label class="chk" title={tr("error, échec, stopped en rouge ; warning, disabled en ambre ; ok, running, active en vert ; adresses IP et MAC en cyan ; dates et heures en violet ; liens en bleu ; invite du shell (utilisateur, hôte, dossier) quand le serveur ne la colore pas")}><input type="checkbox" bind:checked={p.termHighlight} /> {tr("Mettre en couleur les mots-clés, adresses, dates et l'invite du shell")}</label>
      </fieldset>
      <fieldset>
        <legend>{tr("Journalisation")}</legend>
        <label class="chk"><input type="checkbox" bind:checked={p.termLog} /> {tr("Enregistrer l’activité de chaque terminal dans un fichier texte")}</label>
        <div class="row">
          <label for="logdir">{tr("Dossier")}</label>
          <input id="logdir" class="grow" bind:value={p.termLogDir} placeholder={tr("(Documents/Orbiterm/journaux)")} disabled={!p.termLog} spellcheck="false" />
          <button type="button" disabled={!p.termLog} onclick={pickLogDir}>…</button>
        </div>
        <p class="muted">{tr("Un fichier par session ouverte (nom de la session, date et heure), sans les codes de couleur. Effet à la prochaine ouverture.")}</p>
      </fieldset>
    {:else if tab === "style"}
      <div class="preview" style={previewStyle} data-style-preview>
        <div><span style:color={preview.green} style:font-weight={boldWeight}>{tr("claude@serveur")}</span>:<span style:color={preview.blue} style:font-weight={boldWeight}>{tr("~/projets")}</span>$ ls</div>
        <div><span style:color={preview.blue}>docs</span>  <span style:color={preview.magenta}>photo.png</span>  <span style:color={preview.green}>deploy.sh</span>  <span style:color={preview.red}>archive.tar.gz</span></div>
        <div><span style:color={preview.red}>{tr("erreur :")}</span> {tr("fichier introuvable ·")} <span style:color={preview.yellow}>{tr("attention")}</span> · <span style:color={preview.cyan}>192.168.0.10</span></div>
        <div class="swatches">
          {#each ANSI_KEYS as [k] (k)}<span style:background={preview[k]} title={k}></span>{/each}
        </div>
        <div><span style:background={preview.selectionBackground}>{tr("texte sélectionné")}</span> <span class="cur" style:background={preview.cursor} style:color={preview.cursorAccent}>_</span></div>
      </div>

      <fieldset>
        <legend>{tr("Police et couleurs par défaut des nouvelles sessions")}</legend>
        <div class="grid">
          <label for="tf">{tr("Police")}</label>
          <select id="tf" value={fontOther || !fontKnown ? "__other" : canonical(p.termFont)} onchange={(e) => pickFont(e.currentTarget.value)} data-font>
            {#each FONTS as f (f.label)}<option value={f.family}>{f.label}{f.installed ? "" : tr(" — non installée")}</option>{/each}
            <option value="__other">{tr("Autre police…")}</option>
          </select>
          <label for="ts">{tr("Taille")}</label>
          <input id="ts" type="number" min="6" max="40" bind:value={p.termFontSize} />
          {#if fontOther || !fontKnown}
            <label for="tfo">{tr("Nom de la police")}</label>
            <input id="tfo" value={firstName(p.termFont)} onchange={(e) => (p.termFont = familyOf(e.currentTarget.value.trim() || "Cascadia Mono"))} spellcheck="false" placeholder={tr("ex. Iosevka Term")} />
            <span></span><span></span>
          {/if}
          <label for="tt">{tr("Thème")}</label>
          <select id="tt" bind:value={p.termTheme} data-term-theme>
            {#each themeChoices(p.customThemes) as [id, label] (id)}<option value={id}>{label}</option>{/each}
          </select>
          <label for="tsb">{tr("Historique (lignes)")}</label>
          <input id="tsb" type="number" min="100" max="200000" step="1000" bind:value={p.termScrollback} />
        </div>
        <p class="muted">{tr("Les polices de la liste sont livrées avec Orbiterm, rien à installer, et contiennent les icônes des invites décorées (Starship, Powerlevel10k, Oh My Posh…). Consolas, Lucida Console et Courier New viennent de Windows.")}</p>
        <button onclick={applyToAll} disabled={!app.store.sessions.length}>{tr("Appliquer à toutes les sessions enregistrées")}</button>
      </fieldset>

      <fieldset>
        <legend>{tr("Espacements et graisse (tous les terminaux)")}</legend>
        <div class="grid">
          <label for="lh">{tr("Interligne")}</label>
          <span class="range"><input id="lh" type="range" min="1" max="2" step="0.05" bind:value={p.termLineHeight} data-line-height /> {Number(p.termLineHeight).toFixed(2)}</span>
          <label for="ls">{tr("Espace entre les lettres")}</label>
          <span class="range"><input id="ls" type="range" min="0" max="5" step="0.5" bind:value={p.termLetterSpacing} /> {p.termLetterSpacing} px</span>
          <label for="fw">{tr("Texte normal")}</label>
          <select id="fw" bind:value={p.termFontWeight}>{#each WEIGHTS.filter(([w]) => w !== "800") as [w, l] (w)}<option value={w}>{l}</option>{/each}</select>
          <label for="fwb">{tr("Texte gras")}</label>
          <select id="fwb" bind:value={p.termFontWeightBold}>{#each WEIGHTS.filter(([w]) => w !== "300") as [w, l] (w)}<option value={w}>{l}</option>{/each}</select>
        </div>
      </fieldset>

      <fieldset data-themes>
        <legend>{tr("Thèmes de couleurs personnalisés")}</legend>
        {#each p.customThemes as t (t.id)}
          <div class="row theme-row">
            <span class="mini" style:background={t.colors.background} style:color={t.colors.foreground}>Aa</span>
            <span class="grow">{t.name}</span>
            <button class="small" onclick={() => (editingTheme = editingTheme === t.id ? "" : t.id)} data-theme-edit={t.name}>{editingTheme === t.id ? "Fermer" : "Modifier"}</button>
            <button class="small" onclick={() => addTheme(t.id, t.name + " (copie)")}>{tr("Dupliquer")}</button>
            <button class="small" title={tr("Supprimer")} aria-label={tr("Supprimer")} onclick={() => removeTheme(t.id)}><Icon name="trash" size={14} /></button>
          </div>
          {#if editingTheme === t.id && edited}
            <div class="editor" data-theme-editor>
              <div class="row">
                <label for="tn">{tr("Nom")}</label>
                <input id="tn" bind:value={edited.name} spellcheck="false" />
              </div>
              <div class="colors">
                {#each [...BASE_KEYS, ...ANSI_KEYS] as [k, label] (k)}
                  <label class="color">
                    <input type="color" value={edited.colors[k] ?? "#000000"} oninput={(e) => (edited.colors[k] = e.currentTarget.value)} data-color={k} />
                    <span>{tr(label)}</span>
                  </label>
                {/each}
              </div>
              <p class="muted">{tr("L'aperçu en haut montre ce thème s'il est choisi comme thème par défaut.")}</p>
            </div>
          {/if}
        {:else}
          <p class="muted">{tr("Aucun thème personnalisé.")}</p>
        {/each}
        <div class="row">
          <button onclick={() => addTheme(p.termTheme, tr("Mon thème"))} data-theme-new><Icon name="plus" size={14} /> {tr("Nouveau thème (à partir du thème choisi)")}</button>
          <button onclick={() => (importOpen = !importOpen)}>{tr("Importer…")}</button>
        </div>
        {#if importOpen}
          <textarea class="import" bind:value={importText} placeholder={tr('Colle ici un schéma de couleurs JSON (Windows Terminal : { "name": …, "background": "#…", "foreground": …, "black": … })')} spellcheck="false"></textarea>
          <div class="row"><button onclick={importTheme} disabled={!importText.trim()}>{tr("Importer ce thème")}</button></div>
        {/if}
      </fieldset>

      <fieldset>
        <legend>{tr("Image de fond (tous les terminaux)")}</legend>
        <div class="row">
          <input class="grow" readonly value={p.termBgImage} placeholder={tr("(aucune)")} data-bg-path />
          <button onclick={pickBackground} data-bg-pick>{tr("Choisir…")}</button>
          <button onclick={() => (p.termBgImage = "")} disabled={!p.termBgImage}>{tr("Retirer")}</button>
        </div>
        <div class="grid">
          <label for="bgf">{tr("Ajustement")}</label>
          <select id="bgf" bind:value={p.termBgFit} disabled={!p.termBgImage}>
            <option value="cover">{tr("Remplir (recadrée)")}</option>
            <option value="contain">{tr("Adapter (entière)")}</option>
            <option value="center">{tr("Centrer (taille réelle)")}</option>
            <option value="repeat">{tr("Mosaïque")}</option>
          </select>
          <label for="bgo">{tr("Voile du thème")}</label>
          <span class="range"><input id="bgo" type="range" min="0" max="100" step="5" bind:value={p.termBgOpacity} disabled={!p.termBgImage} /> {p.termBgOpacity} %</span>
        </div>
        <p class="muted">{tr("Le voile est la couleur de fond du thème posée sur l'image : plus il est opaque, plus le texte reste lisible.")}</p>
      </fieldset>
    {:else if tab === "ssh"}
      <fieldset>
        <legend>{tr("Connexions SSH")}</legend>
        <div class="row">
          <label for="ka">{tr("Maintien de la connexion (keepalive) toutes les")}</label>
          <input id="ka" class="num" type="number" min="0" max="3600" bind:value={p.keepalive} />
          <span>{tr("secondes (0 = désactivé)")}</span>
        </div>
        <label class="chk" title={tr("Connexion directe ou par rebond, compression, navigateur SFTP, redirection X11 (acceptée ou refusée par le serveur), transfert d'agent")}><input type="checkbox" bind:checked={p.sshBanner} /> {tr("Afficher un encadré d'accueil en haut du terminal (état de la connexion)")}</label>
        <label class="chk"><input type="checkbox" bind:checked={p.sshMonitor} /> {tr("Afficher les informations du serveur sous le terminal (CPU, mémoire, disque, réseau…)")}</label>
      </fieldset>
      <fieldset data-agent>
        <legend>{tr("Agent SSH")}</legend>
        <label class="chk"><input type="checkbox" bind:checked={p.sshAgent} /> {tr("Se connecter avec les clés des agents avant de demander un mot de passe")}</label>
        <label class="chk" title={tr("Le serveur pourra utiliser tes clés pendant la session (rebonds vers d'autres machines) : à réserver aux serveurs de confiance")}><input type="checkbox" bind:checked={p.agentForward} /> {tr("Transférer l'agent aux serveurs (agent forwarding — serveurs de confiance uniquement)")}</label>
        <p class="muted">{tr("Agent du système :")} {agent ? agent.system || tr("aucun détecté") : "…"}</p>
        {#if agent?.keys.length}
          <table class="agent">
            <thead><tr><th>{tr("Clé")}</th><th>{tr("Origine")}</th><th title={tr("Charger la clé à chaque démarrage d'Orbiterm")}>{tr("Au démarrage")}</th><th></th></tr></thead>
            <tbody>
              {#each agent.keys as k (k.fingerprint)}
                <tr data-agent-key={k.comment}>
                  <td title={k.fingerprint}><b>{k.comment || tr("(sans commentaire)")}</b><br /><span class="mono">{k.algorithm} · {k.fingerprint.slice(0, 22)}…</span>{#if k.security_key}<br /><span class="muted" data-agent-sk>{tr("clé de sécurité FIDO2 : à toucher à chaque connexion")}</span>{/if}{#if k.certificate}<br /><span class="muted" data-agent-cert>{k.certificate}</span>{/if}</td>
                  <td class="src" title={k.source}>{k.internal ? k.source.split(/[\\/]/).pop() : tr("agent du système")}</td>
                  <td class="c">{#if k.internal}<input type="checkbox" checked={p.agentKeys.includes(k.source)} onchange={(e) => toggleStartup(k.source, e.currentTarget.checked)} />{/if}</td>
                  <td class="c">{#if k.internal}<button type="button" class="small" title={tr("Retirer de l'agent")} aria-label={tr("Retirer")} onclick={() => removeAgentKey(k.fingerprint, k.source)}><Icon name="trash" size={14} /></button>{/if}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {:else if agent}
          <p class="muted">{tr("Aucune clé chargée.")}</p>
        {/if}
        <div class="row">
          <button type="button" onclick={addAgentKey} data-agent-add><Icon name="key" size={14} /> {tr("Charger une clé dans l'agent Orbiterm…")}</button>
        </div>
        <p class="muted">{tr("Les clés de l'agent Orbiterm restent en mémoire jusqu'à la fermeture d'Orbiterm ; leur phrase secrète n'est demandée qu'une fois.")}</p>
      </fieldset>
      <fieldset>
        <legend>{tr("Valeurs par défaut des nouvelles sessions SSH")}</legend>
        <label class="chk"><input type="checkbox" bind:checked={p.sshSftp} /> {tr("Ouvrir le navigateur SFTP avec la session")}</label>
        <label class="chk"><input type="checkbox" bind:checked={p.sshX11} /> {tr("Redirection X11")}</label>
        <label class="chk"><input type="checkbox" bind:checked={p.sshCompression} /> {tr("Compression")}</label>
      </fieldset>
      <fieldset>
        <legend>{tr("OpenSSH")}</legend>
        <label class="chk">
          <input type="checkbox" bind:checked={p.sshConfigLive} />
          {tr("Afficher les hôtes de ~/.ssh/config dans l'arbre des sessions (lus en direct : une modification du fichier apparaît aussitôt)")}
        </label>
      </fieldset>
    {:else if tab === "x11"}
      <fieldset>
        <legend>{tr("Serveur X")}</legend>
        <label class="chk"><input type="checkbox" bind:checked={p.xAutoStart} /> {tr("Démarrer automatiquement le serveur X à l'ouverture d'une session avec X11")}</label>
        <p class="status">
          <Icon name={app.xserver?.running ? "xserver" : "xserver_off"} size={18} />
          {#if !app.xserver?.kind}
            {tr("Aucun serveur X détecté. Installe VcXsrv (recommandé) ou Xming ; Orbiterm le lancera en mode multi-fenêtres.")}
            {#if app.xserver?.installable}
              <br /><button type="button" onclick={installX} disabled={xInstalling} data-x-install><Icon name="download" size={14} /> {tr("Installer VcXsrv…")}</button>
              {#if xProgress}<br /><span class="muted" data-x-progress>{xProgress}</span>{/if}
            {/if}
          {:else if app.xserver.kind === "native"}
            {tr("Serveur X du système ({display})", { display: app.xserver.display })}
          {:else}
            {app.xserver.kind === "vcxsrv" ? "VcXsrv" : "Xming"} — {app.xserver.path}<br />
            {tr("État :")} {app.xserver.running ? tr("actif sur {display}", { display: app.xserver.display }) : tr("arrêté")}
          {/if}
        </p>
      </fieldset>
    {:else}
      <fieldset>
        <legend>{tr("Apparence")}</legend>
        <div class="row">
          <label for="uit">{tr("Thème de l'interface")}</label>
          <select id="uit" bind:value={p.uiTheme} data-uitheme>
            {#each [true, false] as modern (modern)}
              <optgroup label={modern ? tr("Style moderne") : tr("Style classique")}>
                {#each UI_THEMES.filter((t) => t.modern === modern) as t (t.id)}<option value={t.id}>{t.label}</option>{/each}
              </optgroup>
            {/each}
          </select>
        </div>
        {#if themeOf(p.uiTheme).modern}
          <label class="chk"><input type="checkbox" bind:checked={p.treeTight} data-tree-tight /> {tr("Liste des sessions serrée (pour les longues listes)")}</label>
        {/if}
        <div class="row">
          <label for="uil">{tr("Langue")} (language)</label>
          <select id="uil" bind:value={p.uiLang} data-uilang>
            <option value="auto">{tr("Celle du système")} ({systemLang() === "fr" ? "Français" : "English"})</option>
            <option value="fr">Français</option>
            <option value="en">English</option>
          </select>
        </div>
      </fieldset>
      <fieldset>
        <legend>{tr("Éléments de la fenêtre")}</legend>
        {#if !themeOf(p.uiTheme).modern}
          <label class="chk"><input type="checkbox" bind:checked={p.menubar} /> {tr("Barre de menus")}</label>
          <label class="chk"><input type="checkbox" bind:checked={p.toolbar} /> {tr("Barre d'outils")}</label>
        {/if}
        <label class="chk"><input type="checkbox" bind:checked={p.sidebar} /> {tr("Barre latérale (sessions, outils, macros, SFTP)")}</label>
        <label class="chk"><input type="checkbox" bind:checked={p.statusbar} /> {themeOf(p.uiTheme).modern ? tr("Barre d'état (seulement quand un tunnel, un serveur, MultiExec ou un enregistrement est actif)") : tr("Barre d'état")}</label>
        <label class="chk"><input type="checkbox" bind:checked={p.termBar} /> {tr("Bandeau au-dessus des terminaux distants (copier, coller, SFTP, fermer la session…)")}</label>
        <div class="row">
          <label for="sw">{tr("Largeur de la barre latérale")}</label>
          <input id="sw" class="num" type="number" min="180" max="600" bind:value={p.sidebarWidth} /> px
        </div>
      </fieldset>
      <fieldset>
        <legend>{tr("Bureaux à distance")}</legend>
        <label class="chk"><input type="checkbox" bind:checked={p.rdpGpu} data-rdp-gpu /> {tr("Dessiner le bureau distant avec la carte graphique (décocher en cas d'image noire)")}</label>
      </fieldset>
    {/if}
  </div>

  {#snippet actions()}
    <button class="reset" onclick={reset}>{tr("Valeurs par défaut")}</button>
    <span class="grow"></span>
    <button class="primary dlg" onclick={save}>OK</button>
    <button class="dlg" onclick={() => (app.showSettings = false)}>{tr("Annuler")}</button>
  {/snippet}
</Modal>

<style>
  table.agent {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
    margin: 4px 0;
  }
  table.agent th {
    text-align: left;
    font-weight: 600;
    border-bottom: 1px solid var(--chrome-border);
    padding: 2px 4px;
  }
  table.agent td {
    padding: 3px 4px;
    border-bottom: 1px solid var(--row-border);
    vertical-align: middle;
  }
  table.agent .mono {
    font-family: var(--mono, monospace);
    font-size: 11px;
    color: var(--muted);
  }
  table.agent .src {
    max-width: 160px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  table.agent .c {
    text-align: center;
  }
  .tabs {
    display: flex;
    gap: 2px;
    border-bottom: 1px solid var(--chrome-border-dark);
    margin: -4px 0 0;
  }
  .tabs button {
    flex-direction: column;
    gap: 2px;
    min-width: 76px;
    padding: 5px 8px 4px;
    border: 1px solid transparent;
    border-bottom: none;
    border-radius: 3px 3px 0 0;
    background: none;
    font-size: 12px;
  }
  .tabs button.on {
    background: var(--panel);
    border-color: var(--chrome-border-dark);
    margin-bottom: -1px;
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .panel {
    min-height: 330px;
    padding-top: 10px;
  }
  fieldset {
    border: 1px solid var(--chrome-border);
    margin: 0 0 10px;
    padding: 6px 12px 10px;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  legend {
    color: var(--brand);
    font-weight: 600;
    padding: 0 4px;
  }
  .chk {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .row input:not(.num):not([type="checkbox"]),
  .row select {
    flex: 1;
  }
  .grid {
    display: grid;
    grid-template-columns: auto 1fr auto 1fr;
    gap: 6px 10px;
    align-items: center;
  }
  .num {
    width: 70px;
  }
  fieldset > button {
    align-self: flex-start;
  }
  .status {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    background: var(--chrome);
    border: 1px solid var(--chrome-border);
    padding: 8px;
    margin: 0;
  }
  .muted {
    margin: 0;
  }
  .grow {
    flex: 1;
  }
  .dlg {
    min-width: 90px;
    justify-content: center;
  }
  .preview {
    border: 1px solid var(--chrome-border-dark);
    border-radius: 4px;
    padding: 8px 10px;
    margin: 0 0 10px;
    overflow: hidden;
  }
  .preview > div {
    white-space: pre;
  }
  .preview .swatches {
    white-space: normal;
    display: flex;
    gap: 3px;
    margin: 4px 0;
  }
  .preview .swatches span {
    width: 18px;
    height: 12px;
    border-radius: 2px;
  }
  .preview .cur {
    padding: 0 1px;
  }
  .range {
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }
  .range input {
    flex: 1;
    min-width: 80px;
  }
  .theme-row .mini {
    width: 34px;
    text-align: center;
    border: 1px solid var(--chrome-border);
    border-radius: 3px;
    font-family: var(--mono, monospace);
    font-size: 11px;
  }
  .small {
    padding: 2px 8px;
    font-size: 12px;
  }
  .editor {
    border: 1px dashed var(--chrome-border-dark);
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .colors {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 4px 10px;
  }
  .color {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
  }
  .color input {
    width: 28px;
    height: 20px;
    padding: 0;
    border: 1px solid var(--chrome-border);
  }
  .import {
    min-height: 80px;
    font-family: var(--mono, monospace);
    font-size: 11px;
  }
</style>
