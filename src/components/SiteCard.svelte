<script lang="ts">
  import { copyText } from "../lib/clipboard";
  import { open as pickFolder, save as pickSave } from "@tauri-apps/plugin-dialog";
  import { api, errorMessage, type Action, type Project, type CustomAction, type SiteLogin, type SiteToolsView } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";
  import StatusBadge from "./StatusBadge.svelte";
  import CopyCommand from "./CopyCommand.svelte";
  import LogsDialog from "./LogsDialog.svelte";
  import RemoveSiteDialog from "./RemoveSiteDialog.svelte";
  import RenameSiteDialog from "./RenameSiteDialog.svelte";
  import MailDialog from "./MailDialog.svelte";
  import DetailsDialog from "./DetailsDialog.svelte";
  import SnapshotsDialog from "./SnapshotsDialog.svelte";
  import DatabaseDialog from "./DatabaseDialog.svelte";
  import SiteSettingsDialog from "./SiteSettingsDialog.svelte";
  import AddonsDialog from "./AddonsDialog.svelte";
  import DuplicateDialog from "./DuplicateDialog.svelte";
  import SaveKitDialog from "./SaveKitDialog.svelte";
  import SiteToolsDialog from "./SiteToolsDialog.svelte";
  import GitDialog from "./GitDialog.svelte";
  import EnvironmentsDialog from "./EnvironmentsDialog.svelte";
  import ShareDialog from "./ShareDialog.svelte";
  import { siteRequests } from "../lib/requests.svelte";
  import { tick } from "svelte";
  import { projectTypeLabel } from "../lib/labels";
  import { ui } from "../lib/mode.svelte";

  let {
    project,
    onError,
    adminLinks = {},
    loginTypes = [],
    onRefresh,
    note = "",
    branch = undefined,
    onNoteChanged,
    pinned = false,
    onTogglePin,
    httpStatus = undefined,
    scratchUntil = undefined,
    unfinished = false,
  }: {
    project: Project;
    onError: (msg: string) => void;
    adminLinks?: Record<string, string>;
    loginTypes?: string[];
    onRefresh?: () => void;
    /** The person's own note about the site. */
    note?: string;
    /** Checked-out Git branch; undefined when the folder isn't a repository. */
    branch?: string;
    onNoteChanged?: () => void;
    pinned?: boolean;
    onTogglePin?: () => void;
    /** The site's last HTTP status, when it's running. */
    httpStatus?: number;
    /** When a scratch site is deleted (seconds since 1970). */
    scratchUntil?: number;
    /** Portside made this site and its setup stopped part way. */
    unfinished?: boolean;
  } = $props();
  async function finishSetup() {
    try {
      const started = await api.finishSetup(project.name);
      jobs.add(started, `Finishing setup of ${project.name}`, { project: project.name });
      const stop = jobs.whenFinished((job) => {
        if (job.id !== started.jobId) return;
        stop();
        onNoteChanged?.();
        onRefresh?.();
      });
    } catch (e) {
      onError(String(e));
    }
  }
  const scratchDays = $derived(scratchUntil ? Math.max(0, Math.ceil((scratchUntil * 1000 - Date.now()) / 86_400_000)) : null);
  async function keepSite() {
    try {
      await api.keepSite(project.name);
      onNoteChanged?.();
    } catch (err) {
      onError(errorMessage(err));
    }
  }

  let editingNote = $state(false);
  let noteText = $state("");
  async function saveNote(e: SubmitEvent) {
    e.preventDefault();
    try {
      await api.setSiteNote(project.name, noteText);
      editingNote = false;
      onNoteChanged?.();
    } catch (err) {
      onError(errorMessage(err));
    }
  }

  async function backup() {
    const folder = await pickFolder({ directory: true, multiple: false, title: `Back up ${project.name} to…` });
    if (typeof folder !== "string") return;
    const d = new Date();
    const pad = (n: number) => String(n).padStart(2, "0");
    const stamp = `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}-${pad(d.getHours())}${pad(d.getMinutes())}`;
    try {
      const b = await api.backupSite(project.name, folder, stamp);
      jobs.add(b.job, `Backing up ${project.name}`, { project: project.name });
    } catch (err) {
      onError(errorMessage(err));
    }
  }

  const running = $derived(project.status.toLowerCase().startsWith("running"));
  const busy = $derived(jobs.isBusy(project.name));
  const url = $derived(project.primary_url || project.httpsurl || project.httpurl);
  const mailUrl = $derived(project.mailpit_https_url || project.mailpit_url);
  let lastCommand = $state("");

  async function run(action: Action, title: string) {
    try {
      const started = await api.runAction(action, project.name);
      lastCommand = started.command;
      jobs.add(started, `${title} ${project.name}`, { action, project: project.name });
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  // Opens in the browser chosen in Settings, or the system's default.
  async function open(target: string) {
    try {
      await api.openSiteUrl(target, project.name);
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  async function openFolder() {
    try {
      await api.openProjectFolder(project.name);
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  async function openEditor() {
    try {
      await api.openInEditor(project.name);
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  // Only sites Portside set up have a saved admin login.
  let login = $state<SiteLogin | null>(null);
  $effect(() => {
    api.siteLogin(project.name).then((l) => (login = l)).catch(() => (login = null));
  });

  // "More" menu: keyboard friendly, closes on Escape or a click elsewhere.
  let menuOpen = $state(false);
  let showLogs = $state(false);
  let showRemove = $state(false);
  let showRename = $state(false);
  let showMail = $state(false);
  let showDetails = $state(false);
  let showSnapshots = $state(false);
  let showDatabase = $state(false);
  let showSettings = $state(false);
  let showAddons = $state(false);
  let showDuplicate = $state(false);
  let showTerminal = $state(false);
  let showKit = $state(false);
  let showGit = $state(false);
  let showEnvironments = $state(false);
  let showShare = $state(false);
  // Windows asked for from the command palette.
  $effect(() => {
    if (siteRequests.current?.site !== project.name) return;
    const what = siteRequests.take(project.name);
    const open: Record<string, () => void> = {
      logs: () => (showLogs = true),
      snapshots: () => (showSnapshots = true),
      database: () => (showDatabase = true),
      settings: () => (showSettings = true),
      addons: () => (showAddons = true),
      tools: () => hasTools && (showTools = true),
      git: () => (showGit = true),
      environments: () => (showEnvironments = true),
      share: () => (showShare = true),
      terminal: () => running && (showTerminal = true),
      backup: () => backup(),
      details: () => (showDetails = true),
      note: () => ((noteText = note), (editingNote = true)),
    };
    if (what) open[what]?.();
  });
  let showTools = $state(false);
  // Lists and forms from switched-on Packs for this kind of site.
  let packTools = $state<SiteToolsView | null>(null);
  $effect(() => {
    const kind = (project.type ?? "").toLowerCase();
    api
      .siteTools(kind)
      .then((t) => (packTools = t.tools.length || t.forms.length || t.actions.length || t.installs.length || t.licences.length ? t : null))
      .catch(() => (packTools = null));
  });
  // The person's own actions (Settings), for this kind of site.
  let custom = $state<CustomAction[]>([]);
  $effect(() => {
    const kind = (project.type ?? "").toLowerCase();
    api
      .customActions()
      .then((all) => (custom = all.filter((a) => !a.projectType || a.projectType.toLowerCase() === kind)))
      .catch(() => (custom = []));
  });
  const hasTools = $derived(!!packTools || custom.length > 0);
  const emptyTools: SiteToolsView = { tools: [], forms: [], actions: [], installs: [], licences: [] };

  async function previewSizes() {
    try {
      for (const size of ["laptop", "tablet", "phone"] as const) await api.openPreview(project.name, size);
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  async function savePassport() {
    const path = await pickSave({ defaultPath: `${project.name}-passport.md`, filters: [{ name: "Markdown", extensions: ["md"] }] });
    if (!path) return;
    try {
      await api.saveSitePassport(project.name, path);
    } catch (e) {
      onError(String(e));
    }
  }
  let menu = $state<HTMLDivElement>();
  let moreButton = $state<HTMLButtonElement>();

  const items = () => [...(menu?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];

  async function openMenu() {
    menuOpen = true;
    await tick();
    items()[0]?.focus();
  }

  function choose(action: () => void) {
    menuOpen = false;
    action();
  }

  function menuKeys(e: KeyboardEvent) {
    const list = items();
    const i = list.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape") {
      menuOpen = false;
      moreButton?.focus();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      list[(i + 1) % list.length]?.focus();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      list[(i - 1 + list.length) % list.length]?.focus();
    }
  }

  $effect(() => {
    if (!menuOpen) return;
    const close = (e: MouseEvent) => {
      if (!menu?.contains(e.target as Node) && e.target !== moreButton) menuOpen = false;
    };
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  });

  let passwordCopied = $state(false);
  async function copyPassword() {
    try {
      if (!login) return;
      passwordCopied = await copyText(await api.sitePassword(project.name));
      setTimeout(() => (passwordCopied = false), 1500);
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  const adminUrl = $derived.by(() => {
    const path = adminLinks[(project.type ?? "").toLowerCase()];
    return path && url ? `${url.replace(/\/$/, "")}${path}` : null;
  });

  // One-click login: only for sites Portside created with a saved login,
  // where a switched-on Pack knows how.
  const oneClick = $derived(!!login && loginTypes.includes((project.type ?? "").toLowerCase()));
  let loggingIn = $state(false);

  async function openAdmin() {
    if (!oneClick) {
      if (adminUrl) open(adminUrl);
      return;
    }
    loggingIn = true;
    try {
      await open(await api.adminLogin(project.name));
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      loggingIn = false;
    }
  }
</script>

<article class="card site" aria-label="Site {project.name}">
  <header>
    <div class="title">
      {#if onTogglePin}
        <button
          class={{ pin: true, on: pinned }}
          onclick={onTogglePin}
          aria-pressed={pinned}
          title={pinned ? "Unpin (stop showing first)" : "Pin to show first"}
          aria-label={pinned ? `Unpin ${project.name}` : `Pin ${project.name}`}>{pinned ? "★" : "☆"}</button
        >
      {/if}
      <h3>{project.name}</h3>
      <StatusBadge status={busy ? "working" : project.status} />
      {#if running && httpStatus && httpStatus >= 400 && !busy}
        <span class="http-error" title="The site's home page answered with an error. Open it or check Logs.">Error {httpStatus}</span>
      {/if}
    </div>
    <span class="type muted">
      {projectTypeLabel(project.type)}{#if branch !== undefined}<span class="branch mono" title="Git branch">{branch || "detached"}</span>{/if}
    </span>
  </header>
  {#if unfinished && !busy}
    <p class="unfinished" role="status">
      <span>Setup didn't finish, so the site may show an error page. Portside can pick up where it stopped.</span>
      <button class="btn btn-primary" onclick={finishSetup}>Finish setup</button>
    </p>
  {/if}
  {#if scratchDays !== null}
    <p class="scratch">
      <span>Scratch site: {scratchDays === 0 ? "deleted within the hour" : `deleted with its files in ${scratchDays} ${scratchDays === 1 ? "day" : "days"}`}</span>
      <button class="btn btn-ghost" onclick={keepSite}>Keep it</button>
    </p>
  {/if}
  {#if editingNote}
    <form class="note-edit" onsubmit={saveNote}>
      <input type="text" bind:value={noteText} maxlength="500" placeholder="A note about this site" aria-label="Note" />
      <button class="btn" type="submit">Save</button>
      <button class="btn btn-ghost" type="button" onclick={() => (editingNote = false)}>Cancel</button>
    </form>
  {:else if note}
    <button class="note muted" onclick={() => ((noteText = note), (editingNote = true))} title="Edit note">{note}</button>
  {/if}

  {#if url}
    <button class="link mono" onclick={() => open(url)} disabled={!running} title="Open in your browser">
      {url}
    </button>
  {/if}
  <p class="path mono muted selectable">{project.shortroot || project.approot}</p>

  <div class="actions">
    {#if running}
      <button class="btn" onclick={() => run("stop", "Stopping")} disabled={busy}>Stop</button>
      <button class="btn" onclick={() => run("restart", "Restarting")} disabled={busy}>Restart</button>
    {:else}
      <button class="btn btn-primary" onclick={() => run("start", "Starting")} disabled={busy}>Start</button>
    {/if}
    <button class="btn" onclick={() => url && open(url)} disabled={!running || !url}>Open site</button>
    {#if adminUrl || oneClick}
      <button
        class="btn"
        onclick={openAdmin}
        disabled={!running || loggingIn}
        title={oneClick ? "Open the admin area, already logged in" : "Open the admin area"}
      >
        {loggingIn ? "Logging in…" : "Admin"}
      </button>
    {/if}
    {#if login}
      <button class="btn" onclick={copyPassword} title="Copy the admin password">
        {passwordCopied ? "Copied" : "Password"}
      </button>
    {/if}
    {#if mailUrl}
      <button class="btn" onclick={() => (showMail = true)} disabled={!running} title="Emails this site has sent">
        Mail
      </button>
    {/if}
    <button class="btn" onclick={openFolder}>Folder</button>
    <div class="more">
      <button
        class="btn"
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        aria-label="More actions for {project.name}"
        onclick={() => (menuOpen = !menuOpen)}
        onkeydown={(e) => e.key === "ArrowDown" && openMenu()}
        bind:this={moreButton}>More</button
      >
      {#if menuOpen}
        <div class="menu card" role="menu" tabindex="-1" bind:this={menu} onkeydown={menuKeys}>
          <div class="group" role="group" aria-labelledby="{project.name}-m-look">
            <p class="group-title" id="{project.name}-m-look">Look inside</p>
            <button role="menuitem" onclick={() => choose(openEditor)}>Open in editor</button>
            <button role="menuitem" onclick={() => choose(() => (showDatabase = true))}>Database…</button>
            <button role="menuitem" onclick={() => choose(() => (showLogs = true))} disabled={!running}>Logs…</button>
            <button role="menuitem" onclick={() => choose(() => (showTerminal = true))} disabled={!running}>Terminal…</button>
            <button role="menuitem" onclick={() => choose(previewSizes)} disabled={!running}>Phone, tablet and laptop sizes</button>
            <button role="menuitem" onclick={() => choose(() => (showDetails = true))}>Where's my stuff?</button>
          </div>
          <div class="group" role="group" aria-labelledby="{project.name}-m-set">
            <p class="group-title" id="{project.name}-m-set">Set up</p>
            <button role="menuitem" onclick={() => choose(() => (showSettings = true))} disabled={busy}>Site settings…</button>
            <button role="menuitem" onclick={() => choose(() => (showAddons = true))}>Add-ons…</button>
            {#if hasTools}
              <button role="menuitem" onclick={() => choose(() => (showTools = true))}>Tools…</button>
            {/if}
            <button role="menuitem" onclick={() => choose(() => (showGit = true))}>Git…</button>
            <button role="menuitem" onclick={() => choose(() => (showEnvironments = true))}>Environments…</button>
          </div>
          <div class="group" role="group" aria-labelledby="{project.name}-m-save">
            <p class="group-title" id="{project.name}-m-save">Save and share</p>
            <button role="menuitem" onclick={() => choose(() => (showSnapshots = true))}>Snapshots…</button>
            <button role="menuitem" onclick={() => choose(backup)} disabled={busy}>Back up to a folder…</button>
            <button role="menuitem" onclick={() => choose(() => (showDuplicate = true))} disabled={busy}>Copy site…</button>
            <button role="menuitem" onclick={() => choose(() => (showKit = true))} disabled={busy}>Save as Kit…</button>
            <button role="menuitem" onclick={() => choose(() => (showShare = true))}>Open on your phone…</button>
            <button role="menuitem" onclick={() => choose(savePassport)}>Save site passport…</button>
          </div>
          <div class="group" role="group" aria-labelledby="{project.name}-m-site">
            <p class="group-title" id="{project.name}-m-site">This site</p>
            <button role="menuitem" onclick={() => choose(() => ((noteText = note), (editingNote = true)))}>{note ? "Edit note" : "Add a note"}</button>
            <button role="menuitem" onclick={() => choose(() => (showRename = true))} disabled={busy}>Rename…</button>
            <button role="menuitem" class="danger" onclick={() => choose(() => (showRemove = true))} disabled={busy}>Remove site…</button>
          </div>
        </div>
      {/if}
    </div>
  </div>

  {#if showLogs}
    <LogsDialog name={project.name} onClose={() => (showLogs = false)} />
  {/if}
  {#if showSnapshots}
    <SnapshotsDialog {project} {onError} onClose={() => (showSnapshots = false)} />
  {/if}
  {#if showDatabase}
    <DatabaseDialog {project} onClose={() => (showDatabase = false)} />
  {/if}
  {#if showTerminal}
    <!-- Loaded only when opened: the terminal is the largest part of the app. -->
    {#await import("./TerminalDialog.svelte") then m}
      <m.default {project} onClose={() => (showTerminal = false)} />
    {/await}
  {/if}
  {#if showTools && hasTools}
    <SiteToolsDialog
      {project}
      view={packTools ?? emptyTools}
      {custom}
      canLogin={loginTypes.includes((project.type ?? "").toLowerCase())}
      onClose={() => (showTools = false)}
    />
  {/if}
  {#if showShare}
    <ShareDialog {project} onClose={() => (showShare = false)} />
  {/if}
  {#if showEnvironments}
    <EnvironmentsDialog {project} onClose={() => (showEnvironments = false)} />
  {/if}
  {#if showGit}
    <GitDialog {project} onClose={() => (showGit = false)} />
  {/if}
  {#if showKit}
    <SaveKitDialog {project} onClose={() => (showKit = false)} />
  {/if}
  {#if showDuplicate}
    <DuplicateDialog {project} onClose={() => (showDuplicate = false)} onDone={() => onRefresh?.()} />
  {/if}
  {#if showAddons}
    <AddonsDialog {project} onClose={() => (showAddons = false)} />
  {/if}
  {#if showSettings}
    <SiteSettingsDialog {project} onClose={() => (showSettings = false)} />
  {/if}
  {#if showDetails}
    <DetailsDialog {project} {onError} onClose={() => (showDetails = false)} />
  {/if}
  {#if showMail}
    <MailDialog {project} onClose={() => (showMail = false)} />
  {/if}
  {#if showRename}
    <RenameSiteDialog {project} {onError} onClose={() => (showRename = false)} />
  {/if}
  {#if showRemove}
    <RemoveSiteDialog {project} {onError} onClose={() => (showRemove = false)} onRemoved={() => {
        onError(`${project.name} was taken off the list.`);
        onRefresh?.();
      }} />
  {/if}

  {#if lastCommand && ui.pro}
    <footer><CopyCommand command={lastCommand} /></footer>
  {/if}
</article>

<style>
  .more {
    position: relative;
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 10;
    width: 400px;
    max-width: calc(100vw - 32px);
    padding: 6px;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 8px;
    box-shadow: var(--ps-shadow);
  }
  .group {
    display: flex;
    flex-direction: column;
  }
  .group-title {
    margin: 4px 10px 2px;
    font-size: var(--ps-font-size-sm);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--ps-text-muted);
  }
  .menu button {
    text-align: left;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--ps-radius-sm);
    background: none;
    cursor: pointer;
  }
  .menu button:hover:not(:disabled),
  .menu button:focus-visible {
    background: var(--ps-surface-2);
  }
  .menu button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .menu .danger {
    color: var(--ps-error);
  }
  .site {
    padding: var(--ps-space-4);
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-2);
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--ps-space-2);
  }
  .title {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  h3 {
    font-size: var(--ps-font-size-lg);
  }
  .type {
    font-size: var(--ps-font-size-sm);
  }
  .link {
    align-self: flex-start;
    background: none;
    border: 0;
    padding: 0;
    color: var(--ps-accent);
    cursor: pointer;
    text-align: left;
  }
  .link:disabled {
    color: var(--ps-text-muted);
    cursor: default;
  }
  .path {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--ps-space-2);
    margin-top: var(--ps-space-2);
  }
  footer {
    margin-top: var(--ps-space-1);
  }
  .unfinished {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--ps-space-2);
    margin: 0;
    padding: var(--ps-space-2);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-warning-bg);
    font-size: var(--ps-font-size-sm);
  }
  .scratch {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--ps-space-2);
    margin: 0;
    font-size: var(--ps-font-size-sm);
    color: var(--ps-text-muted);
  }
  .http-error {
    font-size: var(--ps-font-size-sm);
    padding: 0 6px;
    border-radius: var(--ps-radius-sm);
    background: var(--ps-error-bg);
    color: var(--ps-error);
    white-space: nowrap;
  }
  .pin {
    border: 0;
    background: none;
    padding: 0 2px;
    font-size: var(--ps-font-size-lg);
    line-height: 1;
    color: var(--ps-text-muted);
    cursor: pointer;
  }
  .pin.on {
    color: var(--ps-accent);
  }
  .branch {
    margin-left: var(--ps-space-2);
    padding: 0 6px;
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface-2);
    font-size: var(--ps-font-size-sm);
  }
  .note {
    display: block;
    width: 100%;
    text-align: left;
    border: 0;
    background: none;
    padding: 0;
    font: inherit;
    font-size: var(--ps-font-size-sm);
    cursor: text;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .note-edit {
    display: flex;
    gap: var(--ps-space-2);
  }
  .note-edit input {
    flex: 1;
    min-width: 0;
    font: inherit;
    padding: 4px 8px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
</style>
