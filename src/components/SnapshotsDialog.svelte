<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type Project, type Snapshot } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let { project, onClose, onError }: { project: Project; onClose: () => void; onError: (msg: string) => void } =
    $props();

  let dialog: HTMLDialogElement;
  let list = $state<Snapshot[]>([]);
  let loading = $state(true);
  let label = $state("");
  let note = $state("");
  let confirmRestore = $state<string | null>(null);
  let saveFirst = $state(true);
  let confirmDelete = $state<string | null>(null);
  let error = $state<string | null>(null);
  const busy = $derived(jobs.isBusy(project.name));

  async function load() {
    try {
      list = await api.listSnapshots(project.name);
      error = null;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  // Reload when a snapshot job for this site finishes.
  let wasBusy = false;
  $effect(() => {
    if (wasBusy && !busy) load();
    wasBusy = busy;
  });

  async function take(e: SubmitEvent) {
    e.preventDefault();
    try {
      const started = await api.takeSnapshot(project.name, label, note);
      jobs.add(started, `Snapshot of ${project.name}`, { project: project.name });
      label = "";
      note = "";
    } catch (err) {
      error = errorMessage(err);
    }
  }

  async function restore(name: string) {
    try {
      const started = await api.restoreSnapshot(project.name, name, saveFirst);
      jobs.add(started, `Restoring ${name} into ${project.name}`, { project: project.name });
      confirmRestore = null;
    } catch (err) {
      error = errorMessage(err);
    }
  }

  async function remove(name: string) {
    try {
      await api.deleteSnapshot(project.name, name);
      confirmDelete = null;
      await load();
    } catch (err) {
      error = errorMessage(err);
    }
  }

  async function saveNote(s: Snapshot, value: string) {
    if (value === s.note) return;
    try {
      await api.setSnapshotNote(project.name, s.name, value);
      s.note = value;
    } catch (err) {
      onError(errorMessage(err));
    }
  }

  function size(bytes: number) {
    if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
    return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  }

  onMount(() => {
    dialog.showModal();
    load();
  });
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="snap-title">
  <h2 id="snap-title">Snapshots <span class="muted">{project.name}</span></h2>
  <p class="muted">A snapshot saves the database, so you can go back to it later. Files aren't included.</p>

  <form class="take" onsubmit={take}>
    <input bind:value={label} placeholder="Name (optional), e.g. before theme update" aria-label="Snapshot name" />
    <input bind:value={note} placeholder="Note (optional)" aria-label="Snapshot note" />
    <button class="btn btn-primary" type="submit" disabled={busy}>{busy ? "Working…" : "Take snapshot"}</button>
  </form>

  {#if error}<p class="warn" role="alert">{error}</p>{/if}

  {#if loading}
    <p class="muted">Loading…</p>
  {:else if !list.length}
    <p class="muted">No snapshots yet.</p>
  {:else}
    <ul class="list">
      {#each list as s (s.name)}
        <li>
          <div class="row">
            <div class="info">
              <strong class="mono selectable">{s.name}</strong>
              <span class="muted small">{new Date(s.created * 1000).toLocaleString()} · {size(s.bytes)}</span>
            </div>
            <div class="actions">
              <button class="btn" disabled={busy} onclick={() => ((confirmRestore = s.name), (confirmDelete = null))}>Restore…</button>
              <button class="btn btn-ghost" disabled={busy} onclick={() => ((confirmDelete = s.name), (confirmRestore = null))}>Delete…</button>
            </div>
          </div>
          <input
            class="note"
            value={s.note}
            placeholder="Add a note"
            aria-label="Note for {s.name}"
            onchange={(e) => saveNote(s, e.currentTarget.value)}
          />
          {#if confirmRestore === s.name}
            <div class="confirm" role="alert">
              <p>This replaces the current database of {project.name} with this snapshot.</p>
              <label class="check"><input type="checkbox" bind:checked={saveFirst} /> Take a snapshot of the current database first</label>
              <div class="actions">
                <button class="btn" onclick={() => (confirmRestore = null)}>Cancel</button>
                <button class="btn btn-danger" onclick={() => restore(s.name)}>Restore</button>
              </div>
            </div>
          {/if}
          {#if confirmDelete === s.name}
            <div class="confirm" role="alert">
              <p>Delete this snapshot for good? It can't be undone.</p>
              <div class="actions">
                <button class="btn" onclick={() => (confirmDelete = null)}>Keep</button>
                <button class="btn btn-danger" onclick={() => remove(s.name)}>Delete</button>
              </div>
            </div>
          {/if}
        </li>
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
  p {
    margin: 0 0 var(--ps-space-2);
  }
  input:not([type]) {
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
    min-width: 0;
  }
  .take {
    display: grid;
    grid-template-columns: 1fr 1fr auto;
    gap: var(--ps-space-2);
    margin-bottom: var(--ps-space-3);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-3);
  }
  .list li {
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    padding: var(--ps-space-3);
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: var(--ps-space-2);
    align-items: center;
  }
  .info {
    display: flex;
    flex-direction: column;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    gap: var(--ps-space-2);
    justify-content: flex-end;
  }
  .note {
    width: 100%;
    margin-top: var(--ps-space-2);
    font-size: var(--ps-font-size-sm);
  }
  .confirm {
    margin-top: var(--ps-space-2);
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface-2);
  }
  .check {
    display: flex;
    gap: var(--ps-space-2);
    align-items: center;
    margin-bottom: var(--ps-space-2);
  }
  .small {
    font-size: var(--ps-font-size-sm);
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
