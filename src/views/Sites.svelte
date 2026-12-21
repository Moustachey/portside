<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import type { Action, EngineStatus, Project } from "../lib/api";
  import SiteCard from "../components/SiteCard.svelte";
  import JobPanel from "../components/JobPanel.svelte";

  let {
    projects,
    engine,
    loading,
    problem,
    onRefresh,
    onGlobalAction,
    onError,
  }: {
    projects: Project[];
    engine: EngineStatus | null;
    loading: boolean;
    problem: string | null;
    onRefresh: () => void;
    onGlobalAction: (action: Action) => void;
    onError: (msg: string) => void;
  } = $props();

  let filter = $state("");
  const shown = $derived(
    projects
      .filter((p) => p.name.toLowerCase().includes(filter.trim().toLowerCase()))
      .sort((a, b) => Number(b.status === "running") - Number(a.status === "running") || a.name.localeCompare(b.name)),
  );
  const runningCount = $derived(projects.filter((p) => p.status === "running").length);
</script>

<div class="view">
  <header class="toolbar">
    <div>
      <h1>Sites</h1>
      <p class="muted">{projects.length} {projects.length === 1 ? "site" : "sites"} · {runningCount} running</p>
    </div>
    <div class="tools">
      <label class="visually-hidden" for="site-filter">Filter sites</label>
      <input id="site-filter" class="search" placeholder="Filter sites" bind:value={filter} />
      <button class="btn" onclick={onRefresh} disabled={loading}>{loading ? "Refreshing…" : "Refresh"}</button>
      <button class="btn" onclick={() => onGlobalAction("stop-all")} disabled={runningCount === 0}>Stop all</button>
      <button class="btn" onclick={() => onGlobalAction("poweroff")}>Power off DDEV</button>
    </div>
  </header>

  <JobPanel />

  {#if problem}
    <div class="notice error card" role="alert">
      <strong>Portside can't talk to DDEV.</strong>
      <p>{problem}</p>
      <p>
        <button class="btn" onclick={() => openUrl("https://docs.ddev.com/en/stable/users/install/ddev-installation/")}>
          How to install DDEV
        </button>
        <button class="btn" onclick={onRefresh}>Try again</button>
      </p>
    </div>
  {:else if engine && !engine.running}
    <div class="notice warning card" role="alert">
      <strong>Docker isn't running, so your sites can't start.</strong>
      <p>{engine.problem ?? "Start your Docker app and try again."}</p>
      <p><button class="btn" onclick={onRefresh}>Try again</button></p>
    </div>
    {#if projects.length}
      <div class="grid">
        {#each shown as project (project.name)}
          <SiteCard {project} {onError} />
        {/each}
      </div>
    {/if}
  {:else if !loading && projects.length === 0}
    <div class="empty card">
      <h2>No sites yet</h2>
      <p class="muted">
        Sites you create with DDEV appear here automatically. Creating sites from Portside arrives in the next stage.
        For now, run <code>ddev config</code> and <code>ddev start</code> in a project folder.
      </p>
    </div>
  {:else}
    <div class="grid">
      {#each shown as project (project.name)}
        <SiteCard {project} {onError} />
      {/each}
    </div>
  {/if}
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-4);
  }
  .toolbar {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: var(--ps-space-4);
    flex-wrap: wrap;
  }
  h1 {
    font-size: var(--ps-font-size-xl);
  }
  .toolbar p {
    margin: 2px 0 0;
  }
  .tools {
    display: flex;
    gap: var(--ps-space-2);
    flex-wrap: wrap;
  }
  .search {
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
    min-width: 180px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
    gap: var(--ps-space-4);
  }
  .notice,
  .empty {
    padding: var(--ps-space-5);
  }
  .notice.warning {
    background: var(--ps-warning-bg);
    border-color: var(--ps-paused);
  }
  .notice.error {
    background: var(--ps-error-bg);
    border-color: var(--ps-error);
  }
  .empty h2 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-2);
  }
</style>
