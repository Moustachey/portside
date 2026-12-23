<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type Project } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let { project, onClose, onDone }: { project: Project; onClose: () => void; onDone: () => void } = $props();

  let dialog: HTMLDialogElement;
  // svelte-ignore state_referenced_locally
  let newName = $state(`${project.name}-copy`);
  let domain = $state("ddev.site");
  let busy = $state(false);
  let error = $state<string | null>(null);

  const valid = $derived(/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(newName));
  const cleanDomain = $derived(domain.trim().toLowerCase().replace(/^\.+/, ""));
  const domainOk = $derived(/^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*$/.test(cleanDomain));

  onMount(() => {
    dialog.showModal();
    api.getSettings().then((s) => (domain = s.siteDomain || "ddev.site")).catch(() => {});
  });

  async function copy(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      const made = await api.duplicateSite(project.name, newName, cleanDomain === "ddev.site" ? null : cleanDomain);
      jobs.add(made.job, `Copying ${project.name} to ${newName}`, { project: newName });
      onDone();
      dialog.close();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="dup-title">
  <h2 id="dup-title">Copy {project.name}</h2>
  <form onsubmit={copy}>
    <label class="field">
      <span>Name of the copy</span>
      <input bind:value={newName} autocomplete="off" spellcheck="false" aria-invalid={!valid} />
    </label>
    <label class="field">
      <span>Address</span>
      <span class="address"><span class="mono">{valid ? newName : "…"}.</span><input class="mono" bind:value={domain} spellcheck="false" autocomplete="off" /></span>
    </label>
    {#if !valid}<p class="warn" role="alert">Use lower case letters, numbers and dashes only.</p>{/if}
    <p class="muted">
      Portside copies the files into a new folder next to this one, then copies the database. The original isn't
      changed. A copy of its database stays in the new site's .ddev folder.
    </p>
    {#if error}<p class="warn" role="alert">{error}</p>{/if}
    <div class="buttons">
      <button type="button" class="btn" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="btn btn-primary" disabled={busy || !valid || !domainOk}>{busy ? "Copying files…" : "Copy site"}</button>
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
  .address {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .address input {
    flex: 1;
    min-width: 0;
  }
  input {
    font: inherit;
    padding: 7px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .mono {
    font-family: var(--ps-font-mono);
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
