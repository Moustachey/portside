<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type Project } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let { project, onClose, onError }: { project: Project; onClose: () => void; onError: (msg: string) => void } =
    $props();

  let dialog: HTMLDialogElement;
  let input = $state<HTMLInputElement>();
  // svelte-ignore state_referenced_locally
  let newName = $state(project.name);
  let busy = $state(false);
  // In the dev sandbox, a site Portside didn't create is someone's real site.
  let blocked = $state(false);

  const valid = $derived(/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(newName));
  const changed = $derived(newName !== project.name);

  onMount(async () => {
    dialog.showModal();
    input?.select();
    try {
      const [info, created] = await Promise.all([api.appInfo(), api.createdSites()]);
      blocked = info.sandbox && !created.includes(project.name);
    } catch {
      blocked = false;
    }
  });

  async function rename(e: SubmitEvent) {
    e.preventDefault();
    if (!valid || !changed) return;
    busy = true;
    const name = project.name;
    const target = newName;
    const folder = project.approot;
    try {
      const started = await api.renameSite(name, target, folder);
      const retry = () => api.renameSite(name, target, folder, started.snapshot);
      jobs.add(started, `Renaming ${name} to ${target}`, { project: name, retry });
      dialog.close();
    } catch (err) {
      onError(errorMessage(err));
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="rename-title" aria-describedby="rename-desc">
  <h2 id="rename-title">Rename {project.name}</h2>
  {#if blocked}
    <p id="rename-desc">
      You added this site from your own folders, so the dev sandbox won't rename it. Renaming moves its database,
      and that database is shared with your own DDEV.
    </p>
    <div class="buttons">
      <button class="btn btn-primary" onclick={() => dialog.close()}>OK</button>
    </div>
  {:else}
    <form onsubmit={rename}>
      <label class="field">
        <span>New name</span>
        <input
          bind:this={input}
          bind:value={newName}
          autocomplete="off"
          spellcheck="false"
          aria-invalid={!valid}
          aria-describedby="rename-desc"
        />
      </label>
      {#if !valid}
        <p class="warn" role="alert">Use lower case letters, numbers and dashes only. The name can't start or end with a dash.</p>
      {/if}
      <div id="rename-desc">
        <p>
          The site's address becomes <span class="mono">{valid ? newName : "…"}.ddev.site</span>. Its files stay where
          they are, in <span class="mono selectable">{project.shortroot || project.approot}</span>.
        </p>
        <p class="muted">
          Portside saves the database first, sets the new name, then puts the database back. A copy stays in the
          site's .ddev/db_snapshots folder. The site restarts, which takes a minute or two.
        </p>
      </div>
      <div class="buttons">
        <button type="button" class="btn" onclick={() => dialog.close()}>Cancel</button>
        <button type="submit" class="btn btn-primary" disabled={busy || !valid || !changed}>
          {busy ? "Renaming…" : "Rename"}
        </button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  dialog {
    width: min(480px, calc(100vw - 48px));
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius);
    background: var(--ps-surface);
    color: var(--ps-text);
    padding: var(--ps-space-5);
    box-shadow: var(--ps-shadow);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 35%);
  }
  h2 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-3);
  }
  p {
    margin: 0 0 var(--ps-space-2);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-1);
    margin-bottom: var(--ps-space-3);
  }
  input:not([type]) {
    font: inherit;
    padding: 7px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .warn {
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-error-bg);
    color: var(--ps-error);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--ps-space-2);
    margin-top: var(--ps-space-4);
  }
</style>
