<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type AppInfo, type DdevInfo, type EngineStatus, type PackEntry, type Recommendation, type Usage } from "../lib/api";

  // Stage 0 "Doctor lite": shows what Portside can see. Guided fixes come in Stage 1.
  let app = $state<AppInfo | null>(null);
  let ddev = $state<DdevInfo | null>(null);
  let engine = $state<EngineStatus | null>(null);
  let error = $state<string | null>(null);
  let checking = $state(false);
  let rec = $state<Recommendation | null>(null);
  let usage = $state<Usage>("unknown");
  let packs = $state<PackEntry[]>([]);

  async function loadRecommendation() {
    try {
      rec = await api.engineRecommendation(usage);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function refresh() {
    checking = true;
    error = null;
    try {
      [app, ddev, engine, rec] = await Promise.all([
        api.appInfo(),
        api.ddevInfo(),
        api.engineStatus(),
        api.engineRecommendation(usage),
      ]);
      packs = await api.listPacks();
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
        <dt>Docker context</dt><dd class="mono">{engine.context ?? "Unknown"}</dd>
        <dt>Docker version</dt><dd class="mono">{engine.serverVersion ?? "Unknown"}</dd>
        <dt>Installed apps</dt><dd>{engine.providersInstalled.join(", ") || "None found"}</dd>
        <dt>Docker CLI</dt><dd class="mono selectable">{engine.dockerCli ?? "Not found"}</dd>
      </dl>
    {:else}<p class="muted">Checking…</p>{/if}
  </section>

  <section class="card pad" aria-labelledby="rec-title">
    <h2 id="rec-title">Recommended engine</h2>
    {#if app?.os === "macos" && rec?.choice !== "use-existing"}
    <fieldset class="usage">
      <legend class="muted">I'll mostly use Portside for</legend>
      {#each [["personal", "Personal projects"], ["work", "Work or clients"]] as [value, text] (value)}
        <label>
          <input type="radio" name="usage" {value} bind:group={usage} onchange={loadRecommendation} />
          {text}
        </label>
      {/each}
    </fieldset>
    {/if}
    {#if rec}
      <p class="pick"><strong>{rec.label}</strong> <span class="tag">Recommended</span></p>
      <p>{rec.reason}</p>
      {#each rec.warnings as warning (warning)}<p class="warn" role="note">{warning}</p>{/each}
      {#if rec.alternatives.length}
        <h3 class="muted">Other options</h3>
        <ul>
          {#each rec.alternatives as alt (alt.choice)}
            <li><strong>{alt.label}</strong>: {alt.note}</li>
          {/each}
        </ul>
      {/if}
      <p class="hint muted">Portside doesn't install engines yet. One-click setup arrives in Stage 1.</p>
    {:else}<p class="muted">Checking…</p>{/if}
  </section>

  <section class="card pad">
    <h2>DDEV</h2>
    {#if ddev}
      <dl>
        <dt>Version</dt><dd class="mono">{ddevVersion ?? "Unknown"}</dd>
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
        <dt>Packs</dt><dd>{packs.filter((p) => p.enabled).length} on, {packs.length} available</dd>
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
  h3 {
    font-size: var(--ps-font-size-sm);
    font-weight: 600;
    margin: var(--ps-space-3) 0 var(--ps-space-1);
  }
  ul {
    margin: 0;
    padding-left: var(--ps-space-5);
    display: grid;
    gap: var(--ps-space-1);
  }
  .usage {
    border: 0;
    padding: 0;
    margin: 0 0 var(--ps-space-3);
    display: flex;
    flex-wrap: wrap;
    gap: var(--ps-space-2) var(--ps-space-4);
    align-items: center;
  }
  .usage legend {
    padding: 0;
    margin-bottom: var(--ps-space-1);
    width: 100%;
  }
  .pick {
    display: flex;
    align-items: center;
    gap: var(--ps-space-2);
    margin-bottom: var(--ps-space-1);
  }
  .tag {
    font-size: 11px;
    font-weight: 600;
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--ps-accent);
    color: var(--ps-accent-contrast);
  }
  .warn {
    margin-top: var(--ps-space-2);
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-warning-bg);
  }
  .hint {
    margin-top: var(--ps-space-3);
    font-size: var(--ps-font-size-sm);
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
