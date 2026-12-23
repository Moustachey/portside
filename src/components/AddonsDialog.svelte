<script lang="ts">
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorMessage, type AddOn, type Project } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let { project, onClose }: { project: Project; onClose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let installed = $state<AddOn[]>([]);
  let available = $state<AddOn[]>([]);
  let showAll = $state(false);
  let filter = $state("");
  let loading = $state(true);
  let error = $state<string | null>(null);
  let confirm = $state<AddOn | null>(null);
  const busy = $derived(jobs.isBusy(project.name));

  const isInstalled = (a: AddOn) => installed.some((i) => i.repo === a.repo || i.name === a.name);
  const shown = $derived(
    available
      .filter((a) => !isInstalled(a))
      .filter((a) => `${a.name} ${a.repo} ${a.description}`.toLowerCase().includes(filter.trim().toLowerCase()))
      .slice(0, 80),
  );

  async function load() {
    loading = true;
    error = null;
    try {
      installed = await api.addonsInstalled(project.name);
      available = await api.addonsAvailable(showAll);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  let wasBusy = false;
  $effect(() => {
    if (wasBusy && !busy) api.addonsInstalled(project.name).then((l) => (installed = l)).catch(() => {});
    wasBusy = busy;
  });

  async function install(a: AddOn) {
    try {
      jobs.add(await api.addonInstall(project.name, a.repo), `Adding ${a.name} to ${project.name}`, {
        project: project.name,
      });
      confirm = null;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function remove(a: AddOn) {
    try {
      jobs.add(await api.addonRemove(project.name, a.name), `Removing ${a.name} from ${project.name}`, {
        project: project.name,
      });
    } catch (e) {
      error = errorMessage(e);
    }
  }

  onMount(() => {
    dialog.showModal();
    load();
  });
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="addons-title">
  <h2 id="addons-title">Add-ons <span class="muted">{project.name}</span></h2>
  <p class="muted">Extra services for this site from DDEV's add-on registry, such as Redis, Solr or Elasticsearch.</p>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}

  <h3>In this site</h3>
  {#if loading}
    <p class="muted">Loading…</p>
  {:else if !installed.length}
    <p class="muted">None yet.</p>
  {:else}
    <ul class="list">
      {#each installed as a (a.name)}
        <li>
          <div class="info"><strong>{a.name}</strong> <span class="muted small">{a.repo} {a.version}</span></div>
          <button class="btn" disabled={busy} onclick={() => remove(a)}>Remove</button>
        </li>
      {/each}
    </ul>
  {/if}

  <h3>Available</h3>
  <div class="tools">
    <input bind:value={filter} placeholder="Filter add-ons" aria-label="Filter add-ons" />
    <label class="check"><input type="checkbox" bind:checked={showAll} onchange={load} /> Include community add-ons</label>
  </div>
  {#if !loading}
    <ul class="list scroll">
      {#each shown as a (a.repo)}
        <li>
          <div class="info">
            <strong>{a.name}</strong>
            {#if a.official}<span class="badge">Official</span>{/if}
            <span class="muted small">{a.description}</span>
          </div>
          <div class="actions">
            <button class="btn btn-ghost" onclick={() => openUrl(`https://github.com/${a.repo}`)} title="Read about it on GitHub">About</button>
            <button class="btn" disabled={busy} onclick={() => (confirm = a)}>Add…</button>
          </div>
        </li>
        {#if confirm?.repo === a.repo}
          <li class="confirm" role="alert">
            <p>
              {a.official ? "This official add-on" : "This community add-on, made by someone other than the DDEV team,"} adds files to the
              site's .ddev folder{project.status.toLowerCase().startsWith("running") ? ", then the site restarts" : ""}.
            </p>
            <div class="actions">
              <button class="btn" onclick={() => (confirm = null)}>Cancel</button>
              <button class="btn btn-primary" onclick={() => install(a)}>Add {a.name}</button>
            </div>
          </li>
        {/if}
      {:else}
        <li class="muted">Nothing matches.</li>
      {/each}
    </ul>
  {/if}

  <div class="buttons">
    <button class="btn" onclick={() => dialog.close()}>Close</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(640px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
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
    margin-bottom: var(--ps-space-2);
  }
  h3 {
    font-size: var(--ps-font-size);
    margin: var(--ps-space-4) 0 var(--ps-space-2);
  }
  p {
    margin: 0 0 var(--ps-space-2);
  }
  .tools {
    display: flex;
    gap: var(--ps-space-3);
    align-items: center;
    margin-bottom: var(--ps-space-2);
  }
  .tools input:not([type]) {
    flex: 1;
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .check {
    display: flex;
    gap: var(--ps-space-1);
    align-items: center;
    white-space: nowrap;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .scroll {
    max-height: 320px;
    overflow: auto;
  }
  .list li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--ps-space-2);
    padding: var(--ps-space-2) 0;
    border-bottom: 1px solid var(--ps-border);
  }
  .list li.confirm {
    flex-direction: column;
    align-items: stretch;
    background: var(--ps-surface-2);
    padding: var(--ps-space-2) var(--ps-space-3);
  }
  .info {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .badge {
    font-size: 11px;
    color: var(--ps-accent);
  }
  .small {
    font-size: var(--ps-font-size-sm);
  }
  .actions {
    display: flex;
    gap: var(--ps-space-2);
    justify-content: flex-end;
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
    margin-top: var(--ps-space-4);
  }
</style>
