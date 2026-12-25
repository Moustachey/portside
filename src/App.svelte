<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import type { Update } from "@tauri-apps/plugin-updater";
  import { api, errorMessage, type Action, type AppInfo, type Check, type EngineStatus, type Project, type Settings } from "./lib/api";
  import { applyAccent, applyCustomCss, applyTheme } from "./lib/theme";
  import { applyMode } from "./lib/mode.svelte";
  import { jobs } from "./lib/jobs.svelte";
  import { fixer } from "./lib/fixes.svelte";
  import { checkForUpdate, installUpdate } from "./lib/updater";
  import Sites from "./views/Sites.svelte";
  import Health from "./views/Health.svelte";
  import Setup from "./views/Setup.svelte";
  import SettingsView from "./views/Settings.svelte";
  import Docker from "./views/Docker.svelte";
  import CommandPalette from "./components/CommandPalette.svelte";
  import Tour from "./components/Tour.svelte";
  import type { Command } from "./lib/palette";
  import { copyText } from "./lib/clipboard";
  import { siteRequests, type SiteWindow } from "./lib/requests.svelte";

  type View = "sites" | "health" | "docker" | "settings";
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
  let checks = $state<Check[]>([]);
  let adminLinks = $state<Record<string, string>>({});
  let loginTypes = $state<string[]>([]);
  let startCreating = $state(false);
  let startAdding = $state(false);
  let paletteOpen = $state(false);
  const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform);
  const modKey = isMac ? "⌘" : "Ctrl+";

  /** Run a site action from the palette, as the site card would. */
  async function siteAction(p: Project, action: Action, title: string) {
    try {
      jobs.add(await api.runAction(action, p.name), `${title} ${p.name}`, { action, project: p.name });
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function attempt(fn: () => Promise<unknown>) {
    try {
      await fn();
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  const commands = $derived.by((): Command[] => {
    const go = (v: View) => () => (view = v);
    const list: Command[] = [
      { id: "go-sites", label: "Sites", hint: "Go to", run: go("sites") },
      { id: "go-health", label: "Health", hint: "Go to", keywords: "doctor problems fix", run: go("health") },
      { id: "go-settings", label: "Settings", hint: "Go to", keywords: "preferences browser editor", run: go("settings") },
      ...(settings?.showDocker ? [{ id: "go-docker", label: "Docker", hint: "Go to", keywords: "containers volumes", run: go("docker") }] : []),
      { id: "new-site", label: "New site", keywords: "create", run: () => ((view = "sites"), (startCreating = true)) },
      { id: "add-folder", label: "Add folder…", keywords: "existing import", run: () => ((view = "sites"), (startAdding = true)) },
      { id: "refresh", label: "Refresh sites", run: () => refresh() },
      { id: "start-all", label: "Start all sites", run: () => globalAction("start-all") },
      { id: "stop-all", label: "Stop all sites", run: () => globalAction("stop-all") },
    ];
    for (const p of projects) {
      const running = p.status.toLowerCase().startsWith("running");
      const url = p.primary_url || p.httpsurl || p.httpurl;
      if (running) {
        if (url) list.push({ id: `open-${p.name}`, label: "Open site", hint: p.name, keywords: "browser", run: () => attempt(() => api.openSiteUrl(url, p.name)) });
        list.push({ id: `stop-${p.name}`, label: "Stop", hint: p.name, run: () => siteAction(p, "stop", "Stopping") });
        list.push({ id: `restart-${p.name}`, label: "Restart", hint: p.name, run: () => siteAction(p, "restart", "Restarting") });
      } else {
        list.push({ id: `start-${p.name}`, label: "Start", hint: p.name, run: () => siteAction(p, "start", "Starting") });
      }
      const windows: [SiteWindow, string, string][] = [
        ["snapshots", "Snapshots…", "database backup restore"],
        ["database", "Database…", "export import adminer phpmyadmin"],
        ["settings", "Site settings…", "php version node xdebug limits"],
        ["addons", "Add-ons…", "ddev addon"],
        ["tools", "Tools…", "plugins themes users actions library licences"],
        ["git", "Git…", "commit push pull branch"],
        ["environments", "Environments…", "pull push live staging"],
        ["share", "Open on your phone…", "network lan qr mobile device"],
        ["backup", "Back up to a folder…", "export archive"],
        ["details", "Where's my stuff?", "files database location"],
        ["note", "Add a note", "notes"],
      ];
      if (running) windows.unshift(["logs", "Logs", "errors"], ["terminal", "Terminal…", "shell ssh"]);
      for (const [what, label, keywords] of windows) {
        list.push({ id: `${what}-${p.name}`, label, hint: p.name, keywords, run: () => ((view = "sites"), siteRequests.open(p.name, what)) });
      }
      list.push({
        id: `pin-${p.name}`,
        label: pinned.includes(p.name) ? "Unpin" : "Pin to top",
        hint: p.name,
        keywords: "favourite star",
        run: () => togglePin(p.name),
      });
      list.push({ id: `folder-${p.name}`, label: "Open folder", hint: p.name, keywords: "files finder explorer", run: () => attempt(() => api.openProjectFolder(p.name)) });
      list.push({ id: `editor-${p.name}`, label: "Open in editor", hint: p.name, keywords: "code", run: () => attempt(() => api.openInEditor(p.name)) });
      if (url)
        list.push({
          id: `copy-${p.name}`,
          label: "Copy address",
          hint: p.name,
          keywords: "url link",
          run: async () => {
            if (await copyText(url)) toast = `Copied ${url}`;
          },
        });
    }
    return list;
  });

  /** Keyboard shortcuts: palette, new site, and the three pages. */
  function shortcuts(e: KeyboardEvent) {
    if (!(isMac ? e.metaKey : e.ctrlKey) || e.altKey || !settings?.onboarded) return;
    const key = e.key.toLowerCase();
    const pages: Record<string, View> = { "1": "sites", "2": "health", "3": "settings", ",": "settings" };
    if (key === "k") {
      e.preventDefault();
      paletteOpen = !paletteOpen;
    } else if (key === "n" && !e.shiftKey) {
      e.preventDefault();
      view = "sites";
      startCreating = true;
    } else if (pages[key]) {
      e.preventDefault();
      view = pages[key];
    }
  }

  /** Packs add starters and admin links, so reload both when they change. */
  async function packsChanged() {
    onSettingsChange(await api.getSettings());
    adminLinks = await api.adminLinks().catch(() => ({}));
    loginTypes = await api.adminLoginTypes().catch(() => []);
  }
  let checksAt = 0;
  const problemCount = $derived(checks.filter((c) => c.level === "problem").length);

  /** Health checks are cheap but not free: at most once a minute unless forced. */
  async function runChecks(force = false) {
    if (!force && Date.now() - checksAt < 60_000) return;
    checksAt = Date.now();
    try {
      checks = await api.runDoctor();
    } catch {
      // Health stays as it was; the Health page shows its own errors.
    }
  }

  // Watched folders are re-scanned at most once a minute.
  let syncedAt = 0;
  async function syncFolders() {
    if (Date.now() - syncedAt < 60_000) return;
    syncedAt = Date.now();
    try {
      const r = await api.syncWatchedFolders();
      const parts = [];
      if (r.added.length) parts.push(`Added from your folders: ${r.added.join(", ")}.`);
      if (r.removed.length) parts.push(`No longer in your folders: ${r.removed.join(", ")}.`);
      if (parts.length) toast = parts.join(" ");
    } catch {
      // The site list still shows; Health explains DDEV problems.
    }
  }

  async function refresh() {
    loading = true;
    await syncFolders();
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

  // Pinned sites come first in the list and the tray menu.
  const pinned = $derived(settings?.pinnedSites ?? []);
  async function togglePin(name: string) {
    if (!settings) return;
    const next = pinned.includes(name) ? pinned.filter((n) => n !== name) : [...pinned, name];
    try {
      onSettingsChange(await api.updateSettings({ ...settings, pinnedSites: next }));
    } catch (e) {
      showError(errorMessage(e));
    }
  }
  $effect(() => {
    const ordered = [...projects].sort(
      (a, b) => Number(pinned.includes(b.name)) - Number(pinned.includes(a.name)) || a.name.localeCompare(b.name),
    );
    api
      .setTraySites(ordered.map((p) => ({ name: p.name, running: p.status.toLowerCase().startsWith("running") })))
      .catch(() => {});
  });

  async function traySite(action: string, name: string) {
    const p = projects.find((x) => x.name === name);
    if (!p) return;
    try {
      if (action === "open") {
        await api.openSiteUrl(p.primary_url || p.httpsurl || p.httpurl, name);
      } else if (action === "start" || action === "stop") {
        jobs.add(await api.runAction(action, name), `${action === "start" ? "Starting" : "Stopping"} ${name}`, {
          action,
          project: name,
        });
      }
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function globalAction(action: Action) {
    const titles: Record<string, string> = {
      "start-all": "Starting all sites",
      "stop-all": "Stopping all sites",
      poweroff: "Powering off DDEV",
    };
    try {
      jobs.add(await api.runAction(action), titles[action] ?? action, { action });
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function checkUpdates(manual = false) {
    const result = await checkForUpdate();
    update = result === "failed" ? null : result;
    if (!manual || update) return;
    toast = result === "failed" ? "Couldn't check for updates. Try again later." : "Portside is up to date.";
    setTimeout(() => (toast = null), 3000);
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
    applyMode(s.mode);
    applyAccent(s.accent);
    applyCustomCss(s.customCss);
  }

  onMount(() => {
    let interval: ReturnType<typeof setInterval> | undefined;
    const unlisten: (() => void)[] = [];

    (async () => {
      const [s, appInfo] = await Promise.all([api.getSettings(), api.appInfo()]);
      onSettingsChange(s);
      info = appInfo;
      fixer.openHealth = () => (view = "health");
      fixer.notify = showError;
      fixer.afterFix = () => {
        refresh();
        runChecks(true);
      };
      await jobs.listen();
      await fixer.listen();
      jobs.whenFinished((job) => {
        refresh();
        if (job.status === "failed") {
          showError(job.explanation ? `${job.title} failed: ${job.explanation.title}.` : `${job.title} failed.`);
          runChecks(true);
        }
      });
      unlisten.push(
        await listen("sync://applied", async () => {
          onSettingsChange(await api.getSettings());
          window.dispatchEvent(new Event("portside:synced"));
        }),
      );
      unlisten.push(await listen<string>("sites://paused", () => refresh()));
      unlisten.push(await listen<string>("tray://action", (e) => globalAction(e.payload as Action)));
      unlisten.push(await listen<{ action: string; name: string }>("tray://site", (e) => traySite(e.payload.action, e.payload.name)));
      await refresh();
      adminLinks = await api.adminLinks().catch(() => ({}));
      loginTypes = await api.adminLoginTypes().catch(() => []);
      runChecks(true);
      // Development builds aren't released, so there's nothing to update to.
      if (s.checkUpdatesOnLaunch && appInfo.build === "release") checkUpdates();
    })();

    // Light polling only while the window is visible (event-driven status arrives in Stage 1).
    interval = setInterval(() => {
      if (document.visibilityState === "visible" && jobs.running.length === 0) refresh();
    }, 15000);
    const onFocus = () => {
      refresh();
      runChecks();
    };
    window.addEventListener("focus", onFocus);

    return () => {
      clearInterval(interval);
      window.removeEventListener("focus", onFocus);
      unlisten.forEach((u) => u());
    };
  });

  const nav = $derived<{ id: View; label: string }[]>([
    { id: "sites", label: "Sites" },
    { id: "health", label: "Health" },
    ...(settings?.showDocker ? [{ id: "docker" as View, label: "Docker" }] : []),
    { id: "settings", label: "Settings" },
  ]);
</script>

<svelte:window onkeydown={shortcuts} />

{#if settings && info && !settings.onboarded}
  <Setup
    {settings}
    os={info.os}
    trayAvailable={info.trayAvailable}
    onDone={(saved, createSite) => {
      onSettingsChange(saved);
      packsChanged();
      refresh();
      runChecks(true);
      view = "sites";
      startCreating = createSite;
    }}
  />
{:else}
<div class="shell">
  <nav class="sidebar" aria-label="Main">
    <div class="brand">Portside</div>
    {#if info?.sandbox}
      <div class="sandbox" title="DDEV settings and sites are kept separate from your own DDEV setup">Dev sandbox</div>
    {/if}
    <ul>
      {#each nav as item (item.id)}
        <li>
          <button data-tour="nav-{item.id}" class={["nav-item", { active: view === item.id }]} aria-current={view === item.id ? "page" : undefined} onclick={() => (view = item.id)}>
            {item.label}
            {#if item.id === "health" && problemCount > 0}
              <span class="badge" aria-label="{problemCount} {problemCount === 1 ? 'problem' : 'problems'}">{problemCount}</span>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
    <button class="search" data-tour="search" onclick={() => (paletteOpen = true)} title="Find a site or an action">
      <span>Search</span><kbd>{modKey}K</kbd>
    </button>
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
      <Sites
        {projects}
        {engine}
        {loading}
        {problem}
        onRefresh={refresh}
        onGlobalAction={globalAction}
        onError={showError}
        {adminLinks}
        {loginTypes}
        onPacksChanged={packsChanged}
        bind:creating={startCreating}
        bind:adding={startAdding}
        sandbox={info?.sandbox ?? false}
        {pinned}
        onTogglePin={togglePin}
      />
    {:else if view === "health"}
      <Health {checks} onRecheck={() => runChecks(true)} />
    {:else if view === "docker" && settings?.showDocker}
      <Docker sandbox={info?.sandbox ?? false} />
    {:else if settings && info}
      <SettingsView {settings} {info} onChange={onSettingsChange} onPacksChanged={packsChanged} onCheckUpdates={() => checkUpdates(true)} />
    {/if}
  </main>

</div>
{/if}

{#if settings?.onboarded && !settings.tourDone && view === "sites" && !startCreating}
  <Tour
    {modKey}
    onDone={async () => {
      if (!settings) return;
      try {
        onSettingsChange(await api.updateSettings({ ...settings, tourDone: true }));
      } catch {
        if (settings) settings.tourDone = true;
      }
    }}
  />
{/if}

{#if paletteOpen}
  <CommandPalette {commands} onClose={() => (paletteOpen = false)} />
{/if}

<!-- Outside the layout so messages show during setup too. -->
{#if toast}
  <div class="toast card" role="status" aria-live="polite">
    <span>{toast}</span>
    <button class="btn btn-ghost" onclick={() => (toast = null)} aria-label="Dismiss">✕</button>
  </div>
{/if}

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
  .nav-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .sandbox {
    margin: -6px 0 var(--ps-space-3);
    font-size: 11px;
    font-weight: 600;
    color: var(--ps-text-muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .badge {
    min-width: 18px;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--ps-error);
    color: #fff;
    font-size: 11px;
    font-weight: 700;
    text-align: center;
  }
  .nav-item:hover {
    background: var(--ps-surface-2);
  }
  .nav-item.active {
    background: var(--ps-accent-soft);
    color: var(--ps-accent);
    font-weight: 600;
  }
  .search {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 6px var(--ps-space-2);
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text-muted);
    cursor: pointer;
  }
  .search:hover {
    color: var(--ps-text);
  }
  kbd {
    font: inherit;
    font-size: 11px;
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
