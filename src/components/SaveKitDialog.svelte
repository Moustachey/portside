<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type Project } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let { project, onClose }: { project: Project; onClose: () => void } = $props();

  let dialog: HTMLDialogElement;
  // svelte-ignore state_referenced_locally
  let kitName = $state(project.name);
  let description = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);

  onMount(() => dialog.showModal());

  async function save(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      jobs.add(await api.saveKit(project.name, kitName, description), `Saving ${project.name} as a Kit`, {
        project: project.name,
      });
      dialog.close();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="kit-title">
  <h2 id="kit-title">Save {project.name} as a Kit</h2>
  <form onsubmit={save}>
    <label class="field"><span>Kit name</span><input bind:value={kitName} maxlength="60" /></label>
    <label class="field"><span>Description <span class="muted">(optional)</span></span><input bind:value={description} maxlength="300" /></label>
    <p class="muted">
      A Kit is a saved copy of this site's files and database. Pick it in New site to start new sites from it. Kits are
      kept by Portside on this computer; manage them in Settings.
    </p>
    {#if error}<p class="warn" role="alert">{error}</p>{/if}
    <div class="buttons">
      <button type="button" class="btn" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="btn btn-primary" disabled={busy || !kitName.trim()}>{busy ? "Saving files…" : "Save Kit"}</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(460px, calc(100vw - 48px));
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
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-1);
    margin-bottom: var(--ps-space-3);
  }
  input {
    font: inherit;
    padding: 7px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  p {
    margin: 0 0 var(--ps-space-2);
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
