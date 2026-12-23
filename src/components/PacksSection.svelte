<script lang="ts">
  // Plain-English names for Pack permissions.
  const PERMISSION_LABELS: Record<string, string> = {
    "run-ddev": "run DDEV commands",
    "read-project-files": "read site files",
    "write-project-files": "change site files",
    "read-other-apps": "read sites from other apps (to copy them)",
    network: "download from the internet",
  };
  function permissionLabel(p: string) {
    return PERMISSION_LABELS[p] ?? p;
  }

  import { onMount } from "svelte";
  import { api, errorMessage, type PackEntry } from "../lib/api";

  // Packs are optional features. Every one starts switched off.
  let { onToggled }: { onToggled: () => void } = $props();

  let packs = $state<PackEntry[]>([]);
  let error = $state<string | null>(null);

  async function load() {
    try {
      packs = await api.listPacks();
      error = null;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function toggle(pack: PackEntry, input: HTMLInputElement) {
    try {
      packs = await api.setPackEnabled(pack.folder, input.checked);
      error = null;
      onToggled();
    } catch (e) {
      error = errorMessage(e);
      input.checked = !input.checked;
    }
  }

  async function openFolder() {
    try {
      await api.openPacksFolder();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  onMount(load);
</script>

<section class="card pad" aria-labelledby="packs-title">
  <h2 id="packs-title">Packs</h2>
  <p class="muted">Packs add optional features. They're all off until you switch them on.</p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <ul>
    {#each packs as pack (pack.source + pack.folder)}
      <li>
        <label class="check">
          <input
            type="checkbox"
            checked={pack.enabled}
            disabled={pack.problems.length > 0}
            onchange={(e) => toggle(pack, e.currentTarget)}
          />
          <span>
            <strong>{pack.manifest?.name ?? pack.folder}</strong>
            {#if pack.manifest}<span class="muted mono">v{pack.manifest.version}</span>{/if}
            {#if pack.source === "user"}<span class="tag">Yours</span>{/if}
            {#if pack.manifest?.description}<span class="desc muted">{pack.manifest.description}</span>{/if}
            {#if pack.manifest?.permissions.length}
              <span class="desc muted">Can: {pack.manifest.permissions.map(permissionLabel).join(", ")}</span>
            {/if}
            {#each pack.problems as problem (problem)}<span class="desc error">{problem}</span>{/each}
          </span>
        </label>
      </li>
    {/each}
  </ul>
  <p class="row">
    <button class="btn" onclick={openFolder}>Open my Packs folder</button>
    <button class="btn" onclick={load}>Reload</button>
  </p>
</section>

<style>
  h2 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-3);
  }
  .pad {
    padding: var(--ps-space-4) var(--ps-space-5);
  }
  ul {
    list-style: none;
    margin: var(--ps-space-3) 0;
    padding: 0;
    display: grid;
    gap: var(--ps-space-3);
  }
  .check {
    display: flex;
    gap: var(--ps-space-2);
    align-items: flex-start;
  }
  .check input {
    margin-top: 3px;
  }
  .desc {
    display: block;
    font-size: var(--ps-font-size-sm);
  }
  .tag {
    font-size: 11px;
    font-weight: 600;
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--ps-accent-soft);
  }
  .error {
    color: var(--ps-error);
  }
  .row {
    display: flex;
    gap: var(--ps-space-2);
  }
</style>
