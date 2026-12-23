<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type ScanResult } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  // Adds sites that already exist on disk, where they are. Nothing is
  // started, moved or changed. A plain folder can be set up as a new site,
  // but only when asked, and never a home folder or a folder of sites.
  let {
    scan,
    sandbox,
    onClose,
    onAdded,
    onError,
  }: {
    scan: ScanResult;
    sandbox: boolean;
    onClose: () => void;
    onAdded: (message: string) => void;
    onError: (msg: string) => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let primary = $state<HTMLButtonElement>();
  // Keep this folder in sync: new sites appear by themselves, removed ones go.
  let watch = $state(true);
  let chosen = $state<Record<string, boolean>>({});
  let busy = $state(false);
  let confirmNew = $state(false);

  const fresh = $derived(scan.found.filter((s) => !s.known));
  const selected = $derived(fresh.filter((s) => chosen[s.approot]));
  const folderName = $derived(scan.folder.split(/[\\/]/).filter(Boolean).pop() ?? scan.folder);

  const same = (a: string, b: string) => a.replace(/[\\/]+$/, "").toLowerCase() === b.replace(/[\\/]+$/, "").toLowerCase();
  // The chosen folder itself, when it has DDEV settings and also holds other
  // sites: probably leftover settings, so it isn't ticked unless asked.
  const isParent = (approot: string) => scan.found.length > 1 && same(approot, scan.folder);

  onMount(() => {
    for (const s of scan.found) if (!s.known && !isParent(s.approot)) chosen[s.approot] = true;
    dialog.showModal();
    // Start on the main button, not the first checkbox.
    primary?.focus();
  });

  async function add() {
    busy = true;
    try {
      const r = await api.registerSites(selected);
      if (watch) await watchFolder();
      const parts = [];
      if (r.added.length) parts.push(`Added ${r.added.length} ${r.added.length === 1 ? "site" : "sites"}.`);
      for (const [name, why] of r.skipped) parts.push(`Skipped ${name}: ${why}.`);
      onAdded(parts.join(" ") || "Nothing to add.");
      dialog.close();
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      busy = false;
    }
  }

  async function watchFolder() {
    const s = await api.getSettings();
    const same = (a: string) => a.replace(/[\\/]+$/, "").toLowerCase() === scan.folder.replace(/[\\/]+$/, "").toLowerCase();
    if (!s.watchedFolders.some(same)) {
      await api.updateSettings({ ...s, watchedFolders: [...s.watchedFolders, scan.folder] });
    }
  }

  async function setUpNew() {
    busy = true;
    try {
      const retry = () => api.addExistingSite(scan.folder);
      jobs.add(await retry(), `Setting up ${folderName}`, { retry });
      dialog.close();
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="add-title">
  <h2 id="add-title">Add sites from {folderName}</h2>

  {#if scan.found.length}
    <p class="muted">
      Portside found these DDEV sites. They're added to your list where they are: nothing is started, moved or changed.
    </p>
    <ul class="list">
      {#each scan.found as site (site.approot)}
        <li>
          <label class="check">
            <input type="checkbox" bind:checked={chosen[site.approot]} disabled={site.known} />
            <span>
              <strong>{site.name}</strong>
              {#if site.known}<span class="tag">Already in your list</span>{/if}
              {#if isParent(site.approot)}<span class="small muted">This folder holds the other sites but also has DDEV settings of its own.</span>{/if}
              <span class="mono small muted">{site.approot}</span>
            </span>
          </label>
        </li>
      {/each}
    </ul>
    <label class="check watch">
      <input type="checkbox" bind:checked={watch} />
      <span>
        <strong>Keep {folderName} in sync</strong>
        <span class="small muted">Sites you add to this folder later appear by themselves, and sites whose folder is gone leave the list. Nothing is started or deleted.</span>
      </span>
    </label>
    {#if sandbox}
      <p class="note small">
        Dev sandbox: these are your real sites. Starting and stopping them here is fine. Removing one only takes it off
        Portside's list: its files and database stay.
      </p>
    {/if}
    <div class="buttons">
      <button class="btn" onclick={() => dialog.close()}>Cancel</button>
      <button class="btn btn-primary" bind:this={primary} onclick={add} disabled={busy || (!selected.length && !watch)}>
        {busy ? "Adding…" : selected.length ? `Add ${selected.length} ${selected.length === 1 ? "site" : "sites"}` : watch ? "Keep in sync" : "Nothing new to add"}
      </button>
    </div>
  {:else}
    <p>There are no DDEV sites in this folder or its subfolders.</p>
    {#if scan.tooBroad}
      <p class="muted">Pick the folder of a single site to set it up as a new one.</p>
      <div class="buttons"><button class="btn" onclick={() => dialog.close()}>Close</button></div>
    {:else}
      <label class="check">
        <input type="checkbox" bind:checked={confirmNew} />
        <span>
          Set up <strong>{folderName}</strong> as a new site
          <span class="small muted">Portside adds DDEV settings to the folder (a .ddev folder) and starts it.</span>
        </span>
      </label>
      <div class="buttons">
        <button class="btn" onclick={() => dialog.close()}>Cancel</button>
        <button class="btn btn-primary" onclick={setUpNew} disabled={busy || !confirmNew}>Set up site</button>
      </div>
    {/if}
  {/if}
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 48px));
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
    margin: 0 0 var(--ps-space-3);
  }
  .list {
    list-style: none;
    padding: 0;
    margin: 0 0 var(--ps-space-3);
    max-height: 340px;
    overflow: auto;
    display: grid;
    gap: var(--ps-space-2);
  }
  .check {
    display: flex;
    gap: var(--ps-space-2);
    align-items: flex-start;
  }
  .watch {
    margin: var(--ps-space-3) 0;
  }
  .check input {
    margin-top: 3px;
  }
  .small {
    display: block;
    font-size: var(--ps-font-size-sm);
    overflow-wrap: anywhere;
  }
  .tag {
    font-size: 11px;
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--ps-surface-2);
    margin-left: 6px;
  }
  .note {
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-warning-bg);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--ps-space-2);
    margin-top: var(--ps-space-3);
  }
</style>
