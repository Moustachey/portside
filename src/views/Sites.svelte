<script lang="ts">
  import type { Action, EngineStatus, Project } from "../lib/api";
  import SiteCard from "../components/SiteCard.svelte";
  import JobPanel from "../components/JobPanel.svelte";
  import { fixer } from "../lib/fixes.svelte";
  import { open as pickFolder } from "@tauri-apps/plugin-dialog";
  import { api, errorMessage, type ScanResult, type SiteLogin } from "../lib/api";
  import AddFolderDialog from "../components/AddFolderDialog.svelte";
  import { copyText } from "../lib/clipboard";
  import NewSiteDialog from "../components/NewSiteDialog.svelte";
  import BulkActionDialog from "../components/BulkActionDialog.svelte";

  let {
    projects,
    engine,
    loading,
    problem,
    onRefresh,
    onGlobalAction,
    onError,
    adminLinks,
    loginTypes = [],
    onPacksChanged,
    creating = $bindable(false),
    adding = $bindable(false),
    sandbox = false,
    pinned = [],
    onTogglePin,
  }: {
    projects: Project[];
    engine: EngineStatus | null;
    loading: boolean;
    problem: string | null;
    onRefresh: () => void;
    onGlobalAction: (action: Action) => void;
    onError: (msg: string) => void;
    adminLinks: Record<string, string>;
    loginTypes?: string[];
    onPacksChanged: () => void;
    creating?: boolean;
    adding?: boolean;
    sandbox?: boolean;
    pinned?: string[];
    onTogglePin?: (name: string) => void;
  } = $props();

  let newLogin = $state<{ site: string; login: SiteLogin } | null>(null);
  let copied = $state(false);

  let scanResult = $state<ScanResult | null>(null);
  let scanning = $state(false);

  /** Look for sites in a folder first; nothing changes until confirmed. */
  async function addFolder() {
    const folder = await pickFolder({ directory: true, multiple: false });
    if (typeof folder !== "string") return;
    scanning = true;
    try {
      scanResult = await api.scanFolder(folder);
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      scanning = false;
    }
  }

  // "Add folder…" from the command palette.
  $effect(() => {
    if (adding) {
      adding = false;
      addFolder();
    }
  });

  async function copyPassword() {
    if (!newLogin) return;
    copied = await copyText(newLogin.login.password);
    setTimeout(() => (copied = false), 1500);
  }

  // Notes and Git branches, kept outside DDEV.
  let notes = $state<Record<string, string>>({});
  let branches = $state<Record<string, string>>({});
  let scratch = $state<Record<string, number>>({});
  let unfinished = $state<string[]>([]);
  let bulk = $state(false);
  async function loadExtras() {
    const folders = Object.fromEntries(projects.map((p) => [p.name, p.approot]));
    try {
      const x = await api.siteExtras(folders);
      notes = x.notes;
      branches = x.branches;
      scratch = await api.scratchSites().catch(() => ({}));
      unfinished = await api.unfinishedSetups().catch(() => []);
    } catch {
      // Optional extras: the list works without them.
    }
  }
  $effect(() => {
    // Notes and servers can arrive from another computer (settings sync).
    const reload = () => loadExtras();
    window.addEventListener("portside:synced", reload);
    return () => window.removeEventListener("portside:synced", reload);
  });
  $effect(() => {
    // Reload when the list of sites changes.
    void projects.map((p) => p.name + p.approot).join();
    loadExtras();
  });

  // Running sites' home pages are checked now and then, so a site that
  // answers with an error shows it on its card.
  let statuses = $state<Record<string, number>>({});
  async function checkStatuses() {
    const urls = projects
      .filter((p) => p.status === "running")
      .map((p) => p.primary_url || p.httpsurl || p.httpurl)
      .filter(Boolean);
    statuses = urls.length ? await api.siteStatuses(urls).catch(() => ({})) : {};
  }
  $effect(() => {
    void projects.map((p) => p.name + p.status).join();
    checkStatuses();
    const timer = setInterval(checkStatuses, 60_000);
    return () => clearInterval(timer);
  });

  let filter = $state("");
  const shown = $derived(
    projects
      .filter((p) => {
        const q = filter.trim().toLowerCase();
        return !q || p.name.toLowerCase().includes(q) || (notes[p.name] ?? "").toLowerCase().includes(q);
      })
      .sort(
        (a, b) =>
          Number(pinned.includes(b.name)) - Number(pinned.includes(a.name)) ||
          Number(b.status === "running") - Number(a.status === "running") ||
          a.name.localeCompare(b.name),
      ),
  );
  // Only "DDEV not found" offers to install it; other errors are shown as they are.
  const ddevMissing = $derived(!!problem && problem.includes("Portside can't find it"));
  const canStart = $derived(engine?.providersInstalled.some((p) => p !== "WSL") ?? false);
  const installed = $derived(!!engine?.dockerCli || canStart);
  const runningCount = $derived(projects.filter((p) => p.status === "running").length);
</script>

<div class="view">
  <header class="toolbar">
    <div>
      <h1>Sites</h1>
      <p class="muted">{projects.length} {projects.length === 1 ? "site" : "sites"} · {runningCount} running</p>
    </div>
    <div class="tools">
      <button class="btn btn-primary" data-tour="new-site" onclick={() => (creating = true)}>New site</button>
      <button class="btn" onclick={addFolder} disabled={scanning}>{scanning ? "Looking…" : "Add folder…"}</button>
      <label class="visually-hidden" for="site-filter">Filter sites</label>
      <input id="site-filter" class="search" placeholder="Filter sites and notes" bind:value={filter} />
      <button class="btn" onclick={onRefresh} disabled={loading}>{loading ? "Refreshing…" : "Refresh"}</button>
      <button class="btn" onclick={() => (bulk = true)} disabled={projects.length < 2}>Run on several…</button>
      <button class="btn" onclick={() => onGlobalAction("stop-all")} disabled={runningCount === 0}>Stop all</button>
      <button class="btn" onclick={() => onGlobalAction("poweroff")}>Power off DDEV</button>
    </div>
  </header>

  <JobPanel />

  {#if newLogin}
    <div class="notice login card" role="status">
      <div>
        <strong>Admin login for {newLogin.site}</strong>
        <p>User <span class="mono">{newLogin.login.user}</span>, password <span class="mono selectable">{newLogin.login.password}</span>. Portside remembers it for you.</p>
      </div>
      <div class="row">
        <button class="btn" onclick={copyPassword}>{copied ? "Copied" : "Copy password"}</button>
        <button class="btn btn-ghost" onclick={() => (newLogin = null)} aria-label="Dismiss">✕</button>
      </div>
    </div>
  {/if}

  {#if bulk}
    <BulkActionDialog {projects} onClose={() => (bulk = false)} />
  {/if}

  {#if scanResult}
    <AddFolderDialog
      scan={scanResult}
      {sandbox}
      onClose={() => (scanResult = null)}
      onAdded={(msg) => {
        onError(msg);
        onRefresh();
      }}
      {onError}
    />
  {/if}

  {#if creating}
    <NewSiteDialog
      {onPacksChanged}
      onClose={() => (creating = false)}
      onCreated={(site, login) => {
        if (login) newLogin = { site, login };
        onRefresh();
      }}
    />
  {/if}

  {#if problem && !ddevMissing}
    <div class="notice warning card" role="alert">
      <strong>Portside couldn't read your sites from DDEV.</strong>
      <p>{problem}</p>
      <p class="row">
        <button class="btn" onclick={() => fixer.openHealth?.()}>Open Health</button>
        <button class="btn" onclick={onRefresh}>Check again</button>
      </p>
    </div>
  {:else if problem}
    <div class="notice info card" role="status">
      <strong>Portside can't find DDEV yet.</strong>
      <p>Portside can download and set it up for you. No password or terminal needed.</p>
      <p class="row">
        <button class="btn btn-primary" onclick={() => fixer.installDdev()} disabled={fixer.installing !== null}>
          {fixer.installing ?? "Install DDEV"}
        </button>
        <button class="btn" onclick={onRefresh}>Check again</button>
      </p>
    </div>
  {:else if engine && !engine.running}
    <div class="notice warning card" role="alert">
      <strong>{installed ? "Docker isn't running" : "Docker isn't set up yet"}, so your sites can't start.</strong>
      {#if canStart}
        <p>Press Start Docker and Portside will take care of the rest.</p>
      {:else}
        <p>{engine.problem ?? "Docker isn't running."}</p>
      {/if}
      <p class="row">
        {#if canStart}
          <button class="btn btn-primary" disabled={fixer.engineStarting} onclick={() => fixer.startEngine()}>
            {fixer.engineStarting ? "Starting Docker…" : "Start Docker"}
          </button>
        {:else if !installed}
          <button class="btn btn-primary" onclick={() => fixer.openHealth?.()}>Set up Docker</button>
        {/if}
        <button class="btn" onclick={onRefresh}>Check again</button>
      </p>
    </div>
    {#if projects.length}
      <div class="grid">
        {#each shown as project (project.name)}
          <SiteCard
            {project}
            {onError}
            {adminLinks}
            {loginTypes}
            {onRefresh}
            note={notes[project.name] ?? ""}
            branch={branches[project.name]}
            onNoteChanged={loadExtras}
            scratchUntil={scratch[project.name]}
          unfinished={unfinished.includes(project.name)}
            pinned={pinned.includes(project.name)}
            httpStatus={statuses[project.primary_url || project.httpsurl || project.httpurl]}
            onTogglePin={() => onTogglePin?.(project.name)}
          />
        {/each}
      </div>
    {/if}
  {:else if !loading && projects.length === 0}
    <div class="empty card">
      <h2>No sites yet</h2>
      <p class="muted">Create your first site, or add a folder you already have. Sites you made with DDEV before show up here too.</p>
      <p class="row center">
        <button class="btn btn-primary" onclick={() => (creating = true)}>New site</button>
        <button class="btn" onclick={addFolder}>Add folder…</button>
      </p>
    </div>
  {:else}
    <div class="grid">
      {#each shown as project (project.name)}
        <SiteCard
          {project}
          {onError}
          {adminLinks}
          {loginTypes}
          {onRefresh}
          note={notes[project.name] ?? ""}
          branch={branches[project.name]}
          onNoteChanged={loadExtras}
          scratchUntil={scratch[project.name]}
          unfinished={unfinished.includes(project.name)}
          pinned={pinned.includes(project.name)}
          httpStatus={statuses[project.primary_url || project.httpsurl || project.httpurl]}
          onTogglePin={() => onTogglePin?.(project.name)}
        />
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
  .row {
    display: flex;
    gap: var(--ps-space-2);
  }
  .notice.info {
    background: var(--ps-accent-soft);
    border-color: var(--ps-accent);
  }
  .notice.login {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--ps-space-3);
  }
  .notice.login p {
    margin: 2px 0 0;
  }
  .center {
    justify-content: center;
  }
  .notice.warning {
    background: var(--ps-warning-bg);
    border-color: var(--ps-paused);
  }
  .empty h2 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-2);
  }
</style>
