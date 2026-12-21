<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type AppInfo, type DdevInfo, type EngineStatus } from "../lib/api";

  // Stage 0 "Doctor lite": shows what Portside can see. Guided fixes come in Stage 1.
  let app = $state<AppInfo | null>(null);
  let ddev = $state<DdevInfo | null>(null);
  let engine = $state<EngineStatus | null>(null);
  let error = $state<string | null>(null);
  let checking = $state(false);

  async function refresh() {
    checking = true;
    error = null;
    try {
      [app, ddev, engine] = await Promise.all([api.appInfo(), api.ddevInfo(), api.engineStatus()]);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      checking = false;
    }
  }

  onMount(refresh);

  const ddevVersion = $derived((ddev?.version?.["DDEV version"] as string | undefined) ?? null);
</script>

<div class="view">
  <header class="toolbar">
    <h1>Status</h1>
    <button class="btn" onclick={refresh} disabled={checking}>{checking ? "Checking…" : "Check again"}</button>
  </header>

  {#if error}<p class="card pad" role="alert">{error}</p>{/if}

  <section class="card pad">
    <h2>Container engine</h2>
    {#if engine}
      <dl>
        <dt>Status</dt>
        <dd class={{ ok: engine.running, bad: !engine.running }}>{engine.running ? "Running" : "Not running"}</dd>
        {#if engine.problem}<dt>Problem</dt><dd>{engine.problem}</dd>{/if}
        <dt>Docker context</dt><dd class="mono">{engine.context ?? "—"}</dd>
        <dt>Docker version</dt><dd class="mono">{engine.serverVersion ?? "—"}</dd>
        <dt>Installed apps</dt><dd>{engine.providersInstalled.join(", ") || "None found"}</dd>
        <dt>Docker CLI</dt><dd class="mono selectable">{engine.dockerCli ?? "Not found"}</dd>
      </dl>
    {:else}<p class="muted">Checking…</p>{/if}
  </section>

  <section class="card pad">
    <h2>DDEV</h2>
    {#if ddev}
      <dl>
        <dt>Version</dt><dd class="mono">{ddevVersion ?? "—"}</dd>
        {#if ddev.problem}<dt>Problem</dt><dd>{ddev.problem}</dd>{/if}
        <dt>Location</dt><dd class="mono selectable">{ddev.path ?? "Not found"}</dd>
      </dl>
    {:else}<p class="muted">Checking…</p>{/if}
  </section>

  <section class="card pad">
    <h2>Portside</h2>
    {#if app}
      <dl>
        <dt>Version</dt><dd class="mono">{app.version}</dd>
        <dt>System</dt><dd class="mono">{app.os} · {app.arch}</dd>
      </dl>
    {/if}
  </section>
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-4);
    max-width: 760px;
  }
  .toolbar {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  h1 {
    font-size: var(--ps-font-size-xl);
  }
  h2 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-3);
  }
  .pad {
    padding: var(--ps-space-4) var(--ps-space-5);
  }
  dl {
    display: grid;
    grid-template-columns: 160px 1fr;
    gap: var(--ps-space-2) var(--ps-space-4);
    margin: 0;
  }
  dt {
    color: var(--ps-text-muted);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .ok {
    color: var(--ps-running);
    font-weight: 600;
  }
  .bad {
    color: var(--ps-error);
    font-weight: 600;
  }
</style>
