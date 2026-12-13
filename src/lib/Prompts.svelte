<!-- Questions and messages shown over the whole window: host key, two-factor answers,
     text to type, confirmation, error, information (see the dialogs section of app.svelte.ts). -->
<script lang="ts">
  import { app } from "./app.svelte";
  import { tr } from "./i18n.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  /** Focuses a field shown in a dialog. WebKitGTK (Linux) ignores the autofocus attribute
   * on elements added after the page has loaded, so the field is focused once on screen. */
  function grabFocus(el: HTMLInputElement) {
    const t = setTimeout(() => {
      el.focus();
      el.select();
    }, 30);
    return { destroy: () => clearTimeout(t) };
  }
</script>

{#if app.hostKeys.length}
  {@const hk = app.hostKeys[0]}
  <Modal title={hk.status === "changed" ? tr("⚠ La clé du serveur a CHANGÉ") : tr("Serveur inconnu")} onclose={() => app.answerHostKey(false)} width="560px">
    <div class="msg">
      <Icon name={hk.status === "changed" ? "warning" : "info"} size={32} />
      <div>
        {#if hk.status === "changed"}
          <p class="danger">
            {tr("La clé d'identification de")} <b>{hk.host}:{hk.port}</b> {tr("ne correspond pas à celle enregistrée. Cela peut indiquer une attaque (interception) — ou une réinstallation du serveur. N'accepte que si tu sais pourquoi la clé a changé.")}
          </p>
        {:else}
          <p>{tr("Première connexion à")} <b>{hk.host}:{hk.port}</b>. {tr("Vérifie que l'empreinte correspond à celle du serveur :")}</p>
        {/if}
        <p class="fp"><span class="muted">{hk.algorithm}</span><br />{hk.fingerprint}</p>
      </div>
    </div>
    {#snippet actions()}
      <button class={hk.status === "changed" ? "danger-btn" : "primary"} onclick={() => app.answerHostKey(true)}>
        {hk.status === "changed" ? tr("Accepter la nouvelle clé") : tr("Faire confiance")}
      </button>
      <button onclick={() => app.answerHostKey(false)}>{tr("Refuser")}</button>
    {/snippet}
  </Modal>
{/if}

{#if app.authAsks.length && !app.hostKeys.length}
  {@const aa = app.authAsks[0]}
  <Modal title={aa.name || tr("Vérification en deux étapes")} onclose={() => app.answerAuth(false)} width="460px">
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <form
      class="auth"
      data-auth-prompt
      onsubmit={(e) => {
        e.preventDefault();
        app.answerAuth(true);
      }}
      onkeydown={(e) => {
        // Enter validates, whatever the number of questions
        if (e.key === "Enter") {
          e.preventDefault();
          app.answerAuth(true);
        }
      }}
    >
      <p class="muted">{aa.user}@{aa.host}</p>
      {#if aa.instructions}<p class="instr">{aa.instructions}</p>{/if}
      {#each aa.prompts as pr, i (i)}
        <label>
          <span>{pr.text || tr("Réponse")}</span>
          {#if i === 0}
            <input class="full" type={pr.echo ? "text" : "password"} autocomplete="one-time-code" spellcheck="false" bind:value={aa.answers[i]} use:grabFocus />
          {:else}
            <input class="full" type={pr.echo ? "text" : "password"} autocomplete="one-time-code" spellcheck="false" bind:value={aa.answers[i]} />
          {/if}
        </label>
      {/each}
    </form>
    {#snippet actions()}
      <button class="primary dlg" onclick={() => app.answerAuth(true)}>{tr("Valider")}</button>
      <button class="dlg" onclick={() => app.answerAuth(false)}>{tr("Annuler")}</button>
    {/snippet}
  </Modal>
{/if}

{#if app.textAsk}
  <Modal title={app.textAsk.title} onclose={() => app.closeAsk(false)}>
    <form
      onsubmit={(e) => {
        e.preventDefault();
        app.closeAsk(true);
      }}
    >
      <input class="full" type={app.textAsk.secret ? "password" : "text"} bind:value={app.textAsk.value} use:grabFocus />
      {#if app.textAsk.check}
        <label class="inline"><input type="checkbox" bind:checked={app.textAsk.checked} /> {app.textAsk.check}</label>
      {/if}
    </form>
    {#snippet actions()}
      <button class="primary dlg" onclick={() => app.closeAsk(true)}>OK</button>
      <button class="dlg" onclick={() => app.closeAsk(false)}>{tr("Annuler")}</button>
    {/snippet}
  </Modal>
{/if}

{#if app.confirmAsk}
  <Modal title={tr("Confirmation")} onclose={() => app.closeConfirm(false)}>
    <div class="msg"><Icon name="warning" size={32} /><p>{app.confirmAsk.message}</p></div>
    {#snippet actions()}
      <button class="danger-btn dlg" onclick={() => app.closeConfirm(true)}>{tr("Oui")}</button>
      <button class="dlg" onclick={() => app.closeConfirm(false)}>{tr("Non")}</button>
    {/snippet}
  </Modal>
{/if}

{#if app.alertText}
  <Modal title={tr("Erreur")} onclose={() => (app.alertText = "")}>
    <div class="msg"><Icon name="warning" size={32} /><p>{app.alertText}</p></div>
    {#snippet actions()}
      <button class="primary dlg" onclick={() => (app.alertText = "")}>OK</button>
    {/snippet}
  </Modal>
{/if}

{#if app.infoText}
  <Modal title={tr("Information")} onclose={() => (app.infoText = "")}>
    <div class="msg"><Icon name="info" size={32} /><p>{app.infoText}</p></div>
    {#snippet actions()}
      <button class="primary dlg" onclick={() => (app.infoText = "")}>OK</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .msg p {
    white-space: pre-line;
  }
  .msg {
    display: flex;
    gap: 14px;
    align-items: flex-start;
  }
  .msg p {
    margin: 0 0 8px;
  }
  .auth {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .auth p {
    margin: 0;
  }
  .auth .instr {
    white-space: pre-line;
  }
  .auth label {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .fp {
    font-family: var(--mono);
    background: var(--chrome);
    border: 1px solid var(--chrome-border);
    padding: 8px;
    word-break: break-all;
  }
  .danger {
    color: var(--danger);
  }
  .full {
    width: 100%;
    box-sizing: border-box;
  }
  .inline {
    display: flex;
    gap: 6px;
    align-items: center;
    margin-top: 10px;
  }
  .dlg {
    min-width: 90px;
    justify-content: center;
  }
</style>
