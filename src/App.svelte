<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type { Update } from "@tauri-apps/plugin-updater";
  import { api, errorMessage, type Action, type AppInfo, type EngineStatus, type Project, type Settings } from "./lib/api";
  import { applyTheme } from "./lib/theme";
  import { jobs } from "./lib/jobs.svelte";
  import { checkForUpdate, installUpdate } from "./lib/updater";
  import Sites from "./views/Sites.svelte";
  import Status from "./views/Status.svelte";
  import SettingsView from "./views/Settings.svelte";

  type View = "sites" | "status" | "settings";
  let view = $state<View>("sites");
  let settings = $state<Settings | null>(null);
  let info = $state<AppInfo | null>(null);
  let engine = $state<EngineStatus | null>(null);
  let projects = $state<Project[]>([]);
  let loading = $state(false);
  let problem = $state<string | null>(null);
  let toast = $state<string | null>(null);
  let update = $state<Update | null>(null);
  let updateProgress = $state<number | null>(null);

  async function refresh() {
    loading = true;
    try {
      // DDEV reports "no projects" when Docker is down, so check the engine too.
      const [list, eng] = await Promise.all([api.listProjects(), api.engineStatus()]);
      projects = list;
      engine = eng;
      problem = null;
    } catch (e) {
      problem = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  function showError(msg: string) {
    toast = msg;
    setTimeout(() => (toast = null), 6000);
  }

  async function globalAction(action: Action) {
    const titles: Record<string, string> = {
      "start-all": "Starting all sites",
      "stop-all": "Stopping all sites",
      poweroff: "Powering off DDEV",
    };
    try {
      jobs.add(await api.runAction(action), titles[action] ?? action);
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function checkUpdates(manual = false) {
    update = await checkForUpdate();
    if (manual && !update) toast = "Portside is up to date.";
    if (manual && !update) setTimeout(() => (toast = null), 3000);
  }

  async function doUpdate() {
    if (!update) return;
    updateProgress = 0;
    try {
      await installUpdate(update, (p) => (updateProgress = p));
    } catch (e) {
      updateProgress = null;
      showError(errorMessage(e));
    }
  }

  function onSettingsChange(s: Settings) {
    settings = s;
    applyTheme(s.theme);
  }

  onMount(() => {
    let interval: ReturnType<typeof setInterval> | undefined;
    const unlisten: (() => void)[] = [];

    (async () => {
      const [s, appInfo] = await Promise.all([api.getSettings(), api.appInfo()]);
      onSettingsChange(s);
      info = appInfo;
      await jobs.listen();
      jobs.whenFinished((job) => {
        refresh();
        if (job.status === "failed") showError(`${job.title} failed. Open the activity panel to see why.`);
      });
      unlisten.push(await listen<string>("tray://action", (e) => globalAction(e.payload as Action)));
      await refresh();
      if (s.checkUpdatesOnLaunch) checkUpdates();
    })();

    // Light polling only while the window is visible (event-driven status arrives in Stage 1).
    interval = setInterval(() => {
      if (document.visibilityState === "visible" && jobs.running.length === 0) refresh();
    }, 15000);
    const onFocus = () => refresh();
    window.addEventListener("focus", onFocus);

    return () => {
      clearInterval(interval);
      window.removeEventListener("focus", onFocus);
      unlisten.forEach((u) => u());
    };
  });

  const nav: { id: View; label: string }[] = [
    { id: "sites", label: "Sites" },
    { id: "status", label: "Status" },
    { id: "settings", label: "Settings" },
  ];
</script>

<div class="shell">
  <nav class="sidebar" aria-label="Main">
    <div class="brand">Portside</div>
    <ul>
      {#each nav as item (item.id)}
        <li>
          <button class={["nav-item", { active: view === item.id }]} aria-current={view === item.id ? "page" : undefined} onclick={() => (view = item.id)}>
            {item.label}
          </button>
        </li>
      {/each}
    </ul>
    {#if update}
      <div class="update">
        <p>Version {update.version} is ready.</p>
        <button class="btn btn-primary" onclick={doUpdate} disabled={updateProgress !== null}>
          {updateProgress === null ? "Update & restart" : `Updating… ${updateProgress}%`}
        </button>
      </div>
    {/if}
  </nav>

  <main class="content">
    {#if view === "sites"}
      <Sites {projects} {engine} {loading} {problem} onRefresh={refresh} onGlobalAction={globalAction} onError={showError} />
    {:else if view === "status"}
      <Status />
    {:else if settings && info}
      <SettingsView {settings} {info} onChange={onSettingsChange} onCheckUpdates={() => checkUpdates(true)} />
    {/if}
  </main>

  {#if toast}
    <div class="toast card" role="status" aria-live="polite">
      <span>{toast}</span>
      <button class="btn btn-ghost" onclick={() => (toast = null)} aria-label="Dismiss">✕</button>
    </div>
  {/if}
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: var(--ps-sidebar-width) 1fr;
    height: 100%;
  }
  .sidebar {
    background: var(--ps-sidebar-bg);
    border-right: 1px solid var(--ps-border);
    padding: var(--ps-space-5) var(--ps-space-3);
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-4);
  }
  .brand {
    font-weight: 700;
    font-size: var(--ps-font-size-lg);
    padding: 0 var(--ps-space-2);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .nav-item {
    width: 100%;
    text-align: left;
    padding: 7px var(--ps-space-2);
    border: 0;
    border-radius: var(--ps-radius-sm);
    background: transparent;
    cursor: pointer;
  }
  .nav-item:hover {
    background: var(--ps-surface-2);
  }
  .nav-item.active {
    background: var(--ps-accent-soft);
    color: var(--ps-accent);
    font-weight: 600;
  }
  .update {
    margin-top: auto;
    font-size: var(--ps-font-size-sm);
  }
  .update p {
    margin: 0 0 var(--ps-space-2);
  }
  .content {
    overflow: auto;
    padding: var(--ps-space-6);
  }
  .toast {
    position: fixed;
    right: var(--ps-space-5);
    bottom: var(--ps-space-5);
    display: flex;
    gap: var(--ps-space-3);
    align-items: center;
    padding: var(--ps-space-2) var(--ps-space-2) var(--ps-space-2) var(--ps-space-4);
    max-width: 440px;
  }
</style>
