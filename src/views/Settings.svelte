<script lang="ts">
  import { copyText } from "../lib/clipboard";
  import { save, open } from "@tauri-apps/plugin-dialog";
  import { api, errorMessage, type AppInfo, type GlobalSettings, type InstalledApp, type Kit, type Settings } from "../lib/api";
  import { applyCustomCss } from "../lib/theme";
  import SyncSettings from "../components/SyncSettings.svelte";
  import Term from "../components/Term.svelte";
  import CustomActionsSettings from "../components/CustomActionsSettings.svelte";
  import PacksSection from "../components/PacksSection.svelte";
  import { fixer } from "../lib/fixes.svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";

  let {
    settings,
    info,
    onChange,
    onPacksChanged,
    onCheckUpdates,
  }: {
    settings: Settings;
    info: AppInfo;
    onChange: (s: Settings) => void;
    onPacksChanged: () => void;
    onCheckUpdates: () => void;
  } = $props();

  let message = $state<{ kind: "ok" | "error"; text: string } | null>(null);
  let apps = $state<{ browsers: InstalledApp[]; editors: InstalledApp[] } | null>(null);
  const accents = [
    ["blue", "Blue"],
    ["green", "Green"],
    ["orange", "Orange"],
    ["pink", "Pink"],
    ["purple", "Purple"],
    ["slate", "Slate"],
  ];
  // svelte-ignore state_referenced_locally
  let css = $state(settings.customCss);

  let kitList = $state<Kit[]>([]);
  let kitConfirm = $state<string | null>(null);
  $effect(() => {
    api.listKits().then((k) => (kitList = k)).catch(() => {});
  });
  async function removeKit(id: string) {
    try {
      await api.deleteKit(id);
      kitList = kitList.filter((k) => k.id !== id);
      kitConfirm = null;
    } catch (e) {
      message = { kind: "error", text: errorMessage(e) };
    }
  }

  // DDEV's own global settings.
  let ddevGlobal = $state<(GlobalSettings & { portsLocked: boolean }) | null>(null);
  let ddevDraft = $state<GlobalSettings | null>(null);
  let ddevMessage = $state<string | null>(null);
  let ddevError = $state<string | null>(null);
  let ddevSaving = $state(false);
  async function loadDdevGlobal() {
    try {
      ddevGlobal = await api.globalSettings();
      ddevDraft = { ...ddevGlobal };
      ddevError = null;
    } catch (e) {
      ddevError = errorMessage(e);
    }
  }
  $effect(() => {
    loadDdevGlobal();
  });
  async function saveDdevGlobal() {
    if (!ddevDraft) return;
    ddevSaving = true;
    ddevMessage = ddevError = null;
    try {
      ddevMessage = await api.setGlobalSettings(ddevDraft);
      await loadDdevGlobal();
    } catch (e) {
      ddevError = errorMessage(e);
    } finally {
      ddevSaving = false;
    }
  }
  $effect(() => {
    api.installedApps().then((a) => (apps = a)).catch(() => (apps = { browsers: [], editors: [] }));
  });
  const isMac = $derived(info.os === "macos");
  const trayOk = $derived(info.trayAvailable);
  const trayLabel = $derived(isMac ? "Show Portside in the menu bar" : "Show Portside in the system tray");
  const taskbarLabel = $derived(isMac ? "Show Portside in the Dock" : "Show Portside in the taskbar");

  /** Save a change. If Portside rejects it, the control snaps back. */
  let copying = $state(false);
  let diagSaved = $state<string | null>(null);
  async function copyDiagnostics() {
    copying = true;
    try {
      const d = await api.diagnostics();
      const copied = await copyText(d.text);
      diagSaved = copied ? `Copied, and saved to ${d.path}` : `Saved to ${d.path}`;
    } catch (e) {
      message = { kind: "error", text: errorMessage(e) };
    } finally {
      copying = false;
    }
  }

  /** A new GitHub issue with the version and system filled in. Nothing is sent by itself. */
  function reportProblem() {
    const body = [
      "**What happened?**",
      "",
      "",
      "**What did you expect?**",
      "",
      "",
      "**Steps to see it again**",
      "1. ",
      "",
      `Portside ${info.version} (${info.build}) on ${info.os} ${info.arch}`,
      "",
      "Diagnostics: use Save diagnostics in Settings, then drag the file here. Check it first: it lists site names and folders.",
    ].join("\n");
    const url = `https://github.com/Moustachey/portside/issues/new?body=${encodeURIComponent(body)}`;
    openUrl(url).catch((e) => (message = { kind: "error", text: errorMessage(e) }));
  }

  let backingUp = $state(false);
  async function chooseBackupFolder() {
    const folder = await open({ directory: true, multiple: false, title: "Folder for automatic backups" });
    if (typeof folder === "string") update({ autoBackupFolder: folder });
  }
  async function backupNow() {
    backingUp = true;
    message = null;
    try {
      const n = await api.autoBackupNow();
      message = { kind: "ok", text: n ? `Backed up ${n} ${n === 1 ? "site" : "sites"}.` : "No running sites to back up." };
    } catch (e) {
      message = { kind: "error", text: errorMessage(e) };
    } finally {
      backingUp = false;
    }
  }

  async function update(patch: Partial<Settings>, input?: HTMLInputElement) {
    message = null;
    try {
      const saved = await api.updateSettings({ ...settings, ...patch });
      onChange(saved);
    } catch (e) {
      message = { kind: "error", text: errorMessage(e) };
      if (input?.type === "checkbox") input.checked = !input.checked;
    }
  }

  async function exportSettings() {
    const path = await save({
      defaultPath: "portside-settings.json",
      filters: [{ name: "Portside settings", extensions: ["json"] }],
    });
    if (!path) return;
    try {
      await api.exportSettings(path);
      message = { kind: "ok", text: "Settings exported." };
    } catch (e) {
      message = { kind: "error", text: errorMessage(e) };
    }
  }

  async function importSettings() {
    const path = await open({ multiple: false, filters: [{ name: "Portside settings", extensions: ["json"] }] });
    if (!path || Array.isArray(path)) return;
    try {
      onChange(await api.importSettings(path));
      message = { kind: "ok", text: "Settings imported." };
    } catch (e) {
      message = { kind: "error", text: errorMessage(e) };
    }
  }

  let engineBusy = $state(false);
  let engineMsg = $state<string | null>(null);
  let confirmRemove = $state(false);
  async function engineOff(remove: boolean) {
    engineBusy = true;
    try {
      engineMsg = await api.builtinEngineOff(remove);
      onChange(await api.getSettings());
    } catch (e) {
      engineMsg = errorMessage(e);
    } finally {
      engineBusy = false;
      confirmRemove = false;
    }
  }

  // Settings search: hide sections that don't mention what was typed.
  let query = $state("");
  let view = $state<HTMLDivElement>();
  let noMatch = $state(false);
  $effect(() => {
    const q = query.trim().toLowerCase();
    if (!view) return;
    // Re-run when sections appear or change (mode switch, settings load).
    void settings;
    queueMicrotask(() => {
      if (!view) return;
      let shown = 0;
      for (const s of view.querySelectorAll<HTMLElement>(":scope > section")) {
        const hit = !q || (s.textContent ?? "").toLowerCase().includes(q);
        s.style.display = hit ? "" : "none";
        if (hit) shown++;
      }
      noMatch = !!q && shown === 0;
    });
  });
</script>

<div class="view" bind:this={view}>
  <div class="head">
    <h1>Settings</h1>
    <input class="search" type="search" bind:value={query} placeholder="Find a setting" aria-label="Find a setting" />
  </div>
  {#if noMatch}<p class="muted">No settings mention "{query}".</p>{/if}

  {#if message}
    <p class="message {message.kind}" role={message.kind === "error" ? "alert" : "status"}>{message.text}</p>
  {/if}

  <section class="card pad">
    <h2>Appearance</h2>
    <fieldset>
      <legend class="muted">Theme</legend>
      {#each [["system", "Match my computer"], ["light", "Light"], ["dark", "Dark"]] as [value, label] (value)}
        <label class="radio">
          <input type="radio" name="theme" {value} checked={settings.theme === value} onchange={() => update({ theme: value as Settings["theme"] })} />
          {label}
        </label>
      {/each}
    </fieldset>
    <fieldset>
      <legend class="muted">How much to show</legend>
      <label class="radio">
        <input type="radio" name="mode" value="simple" checked={settings.mode === "simple"} onchange={() => update({ mode: "simple" })} />
        Simple: plain labels, details tucked away
      </label>
      <label class="radio">
        <input type="radio" name="mode" value="pro" checked={settings.mode === "pro"} onchange={() => update({ mode: "pro" })} />
        Pro: DDEV commands, full output and a denser layout
      </label>
    </fieldset>
    <p class="hint muted">Both can do everything. This only changes what you see first.</p>
    <fieldset>
      <legend class="muted">Colour</legend>
      <div class="swatches">
        {#each accents as [id, label] (id)}
          <label class="swatch" title={label}>
            <input type="radio" name="accent" value={id} checked={settings.accent === id} onchange={() => update({ accent: id })} />
            <span class="dot" data-accent-preview={id}></span>
            <span>{label}</span>
          </label>
        {/each}
      </div>
    </fieldset>
    <details>
      <summary>Custom CSS</summary>
      <p class="hint muted">
        Restyle Portside with CSS. Override the --ps- variables (for example --ps-accent or --ps-radius) to change the
        whole app. Clear the box to go back to normal.
      </p>
      <textarea class="mono css" rows="6" spellcheck="false" bind:value={css} oninput={() => applyCustomCss(css)} placeholder=":root {'{'} --ps-radius: 4px; {'}'}"></textarea>
      <p class="row">
        <button class="btn" onclick={() => update({ customCss: css })} disabled={css === settings.customCss}>Save CSS</button>
        <button class="btn btn-ghost" onclick={() => ((css = ""), applyCustomCss(""), update({ customCss: "" }))} disabled={!settings.customCss && !css}>Clear</button>
      </p>
    </details>
  </section>

  <section class="card pad">
    <h2>Where Portside appears</h2>
    <label class="check">
      <input type="checkbox" checked={settings.showTrayIcon && trayOk} disabled={!trayOk} onchange={(e) => update({ showTrayIcon: e.currentTarget.checked }, e.currentTarget)} />
      {trayLabel}
    </label>
    <label class="check">
      <input type="checkbox" checked={settings.showInTaskbar || !trayOk} disabled={!trayOk} onchange={(e) => update({ showInTaskbar: e.currentTarget.checked }, e.currentTarget)} />
      {taskbarLabel}
    </label>
    {#if !trayOk}
      <p class="hint muted">This desktop doesn't support {isMac ? "menu bar" : "tray"} icons, so Portside stays in the taskbar.</p>
    {:else}
      <p class="hint muted">At least one of these stays on, so you can always get back to Portside.</p>
    {/if}

    <label class="check">
      <input type="checkbox" checked={settings.showDocker} onchange={(e) => update({ showDocker: e.currentTarget.checked }, e.currentTarget)} />
      Show a Docker page in the sidebar (containers and volumes, and which site each belongs to)
    </label>

    <fieldset>
      <legend class="muted">When I close the window</legend>
      <label class="radio">
        <input type="radio" name="close" checked={settings.closeBehaviour === "keep-running" && settings.showTrayIcon && trayOk} disabled={!settings.showTrayIcon || !trayOk} onchange={() => update({ closeBehaviour: "keep-running" })} />
        Keep running in the {isMac ? "menu bar" : "tray"}
      </label>
      <label class="radio">
        <input type="radio" name="close" checked={settings.closeBehaviour === "quit" || !settings.showTrayIcon || !trayOk} onchange={() => update({ closeBehaviour: "quit" })} />
        Quit Portside
      </label>
    </fieldset>
  </section>

  <section class="card pad">
    <h2>New sites</h2>
    <label class="field">
      <span class="muted">Address ending for new sites</span>
      <input
        class="mono"
        type="text"
        placeholder="ddev.site"
        value={settings.siteDomain ?? ""}
        onchange={(e) => {
          const v = e.currentTarget.value.trim().toLowerCase().replace(/^\.+/, "");
          update({ siteDomain: v && v !== "ddev.site" ? v : null });
          // Ask once now, so new sites with this ending don't ask each time.
          if (v && v !== "ddev.site") api.applyFix("install-hosts-helper").catch(() => {});
        }}
      />
    </label>
    <p class="hint muted">
      New sites get addresses like my-site.{settings.siteDomain || "ddev.site"}. Leave empty for ddev.site, which works
      without changes to your computer. Other endings (for example local or test) are added to your computer after you allow it
      once. Existing sites keep their addresses, and you can still change the ending for each new site.
    </p>
  </section>

  <section class="card pad">
    <h2>Idle sites</h2>
    <label class="field">
      <span class="muted">Pause a running site nobody has used for</span>
      <select value={String(settings.pauseIdleMinutes ?? 0)} onchange={(e) => update({ pauseIdleMinutes: Number(e.currentTarget.value) })}>
        <option value="0">Never pause</option>
        <option value="15">15 minutes</option>
        <option value="30">30 minutes</option>
        <option value="60">1 hour</option>
        <option value="120">2 hours</option>
        <option value="240">4 hours</option>
      </select>
    </label>
    <p class="hint muted">
      A paused site frees memory and CPU, and keeps its files, database and settings exactly as they were. Press Start to use it
      again (a few seconds). "Used" means anything opening its pages, including a browser tab left open that keeps loading.
    </p>
  </section>

  <section class="card pad">
    <h2>Snapshots</h2>
    <label class="field">
      <span class="muted">Automatic <Term word="snapshot">snapshots</Term> to keep per site</span>
      <select
        value={String(settings.keepAutoSnapshots ?? 0)}
        onchange={(e) => update({ keepAutoSnapshots: Number(e.currentTarget.value) })}
      >
        <option value="0">Keep them all</option>
        {#each [1, 3, 5, 10, 20] as n (n)}<option value={String(n)}>The newest {n}</option>{/each}
      </select>
    </label>
    <p class="hint muted">
      Portside takes a snapshot of the database before a restore, an import or a bigger change. When a new one is taken,
      older automatic ones past this number are deleted. Snapshots you take yourself are never deleted.
    </p>
    <label class="check">
      <input type="checkbox" checked={settings.snapshotOnStop} onchange={(e) => update({ snapshotOnStop: e.currentTarget.checked })} />
      <span>Take a snapshot when I stop a site <span class="muted">(stopping takes a little longer)</span></span>
    </label>
  </section>

  <section class="card pad">
    <h2>Automatic backups</h2>
    <p class="hint muted">
      Off unless you choose a folder. Every few days, Portside saves each running site's files and database there (stopped
      sites are left alone), and removes older automatic backups. Use them with New site, From a backup.
    </p>
    <div class="row">
      <span class="mono selectable path">{settings.autoBackupFolder || "No folder chosen"}</span>
      <button class="btn" onclick={chooseBackupFolder}>Choose…</button>
      {#if settings.autoBackupFolder}
        <button class="btn btn-ghost" onclick={() => update({ autoBackupFolder: null })}>Turn off</button>
      {/if}
    </div>
    {#if settings.autoBackupFolder}
      <div class="pair">
        <label class="field">
          <span class="muted">Back up each site every</span>
          <select value={String(settings.autoBackupDays)} onchange={(e) => update({ autoBackupDays: Number(e.currentTarget.value) })}>
            {#each [1, 2, 3, 7, 14, 30] as n (n)}<option value={String(n)}>{n === 1 ? "day" : `${n} days`}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span class="muted">Keep</span>
          <select value={String(settings.autoBackupKeep)} onchange={(e) => update({ autoBackupKeep: Number(e.currentTarget.value) })}>
            {#each [1, 2, 4, 8, 12, 24] as n (n)}<option value={String(n)}>The newest {n}</option>{/each}
          </select>
        </label>
      </div>
      <p class="row">
        <button class="btn" onclick={backupNow} disabled={backingUp}>{backingUp ? "Backing up…" : "Back up running sites now"}</button>
      </p>
    {/if}
  </section>

  <section class="card pad">
    <h2>Browser and editor</h2>
    <div class="pair">
      <label class="field">
        <span class="muted">Open sites in</span>
        <select value={settings.browser ?? ""} onchange={(e) => update({ browser: e.currentTarget.value || null })}>
          <option value="">My default browser</option>
          {#each apps?.browsers ?? [] as b (b.id)}
            <option value={b.id}>{b.name}</option>
          {/each}
        </select>
      </label>
      <label class="field">
        <span class="muted">Open in editor uses</span>
        <select value={settings.editor ?? ""} onchange={(e) => update({ editor: e.currentTarget.value || null })}>
          <option value="">The first editor found</option>
          {#each apps?.editors ?? [] as ed (ed.id)}
            <option value={ed.id}>{ed.name}</option>
          {/each}
        </select>
      </label>
    </div>
    {#if apps && !apps.editors.length}
      <p class="hint muted">No code editor found. Open in editor works once one is installed, for example Cursor, Visual Studio Code or Zed.</p>
    {/if}
  </section>

  <section class="card pad">
    <h2>DDEV</h2>
    <label class="field">
      <span class="muted">DDEV location (leave empty to find it automatically)</span>
      <input
        class="mono"
        type="text"
        placeholder="Automatic"
        value={settings.ddevPath ?? ""}
        onchange={(e) => update({ ddevPath: e.currentTarget.value.trim() || null })}
      />
    </label>
  </section>

  <section class="card pad">
    <h2>DDEV settings</h2>
    <p class="muted">Settings DDEV uses for every site{info.sandbox ? " (the dev sandbox's own copy)" : ""}.</p>
    {#if ddevError}<p class="message error" role="alert">{ddevError}</p>{/if}
    {#if ddevDraft && ddevGlobal}
      <div class="pair">
        <label class="field">
          <span class="muted">Web port</span>
          <input class="mono" type="text" inputmode="numeric" bind:value={ddevDraft.routerHttpPort} disabled={ddevGlobal.portsLocked} />
        </label>
        <label class="field">
          <span class="muted">Secure web port</span>
          <input class="mono" type="text" inputmode="numeric" bind:value={ddevDraft.routerHttpsPort} disabled={ddevGlobal.portsLocked} />
        </label>
      </div>
      {#if ddevGlobal.portsLocked}
        <p class="hint muted">In the dev sandbox, ports come from your own DDEV settings each time Portside starts.</p>
      {/if}
      {#if info.os === "macos" || info.os === "windows"}
        <label class="field">
          <span class="muted">Faster file syncing (Mutagen)</span>
          <select bind:value={ddevDraft.performanceMode}>
            <option value="none">Off</option>
            <option value="mutagen">On: faster sites with many files</option>
          </select>
        </label>
      {/if}
      <label class="check">
        <input type="checkbox" bind:checked={ddevDraft.instrumentation} />
        Send anonymous usage data to the DDEV project
      </label>
      <p class="row">
        <button
          class="btn"
          onclick={saveDdevGlobal}
          disabled={ddevSaving || JSON.stringify({ ...ddevDraft, portsLocked: ddevGlobal.portsLocked }) === JSON.stringify(ddevGlobal)}
        >
          {ddevSaving ? "Saving…" : "Save DDEV settings"}
        </button>
      </p>
      {#if ddevMessage}<p class="hint" role="status">{ddevMessage}</p>{/if}
    {:else if !ddevError}
      <p class="muted">Loading…</p>
    {/if}
  </section>

  <section class="card pad">
    <h2>Kits</h2>
    <p class="muted">Saved copies of sites to start new ones from. Make one with Save as Kit in a site's More menu.</p>
    {#if kitList.length}
      <ul class="kits">
        {#each kitList as k (k.id)}
          <li>
            <span><strong>{k.name}</strong> <span class="muted small">from {k.fromSite}, {(k.bytes / 1024 / 1024).toFixed(1)} MB</span></span>
            {#if kitConfirm === k.id}
              <span class="row">
                <button class="btn" onclick={() => (kitConfirm = null)}>Keep</button>
                <button class="btn btn-danger" onclick={() => removeKit(k.id)}>Delete</button>
              </span>
            {:else}
              <button class="btn btn-ghost" onclick={() => (kitConfirm = k.id)}>Delete…</button>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted small">No Kits yet.</p>
    {/if}
  </section>

  <PacksSection onToggled={onPacksChanged} />

  {#if info.os === "macos" && !settings.builtinEngine}
    <section class="card pad">
      <h2>Built-in engine <span class="muted">(experimental)</span></h2>
      <p class="muted">
        Run Docker in a small Linux virtual machine that Portside manages (Lima, free and open source), instead of a
        Docker app. It downloads about 1 GB the first time and takes a few minutes. Your own Docker app and its sites are
        left as they are, but stop their sites first: two engines can't share the web ports.
      </p>
      <p class="row">
        <button class="btn" onclick={() => fixer.installEngine()} disabled={fixer.engineInstalling !== null}>
          {fixer.engineInstalling ?? "Set up the built-in engine"}
        </button>
      </p>
    </section>
  {/if}

  {#if settings.builtinEngine}
    <section class="card pad">
      <h2>Built-in engine</h2>
      <p class="muted">Docker runs inside Portside's own Linux system on this computer.</p>
      {#if engineMsg}<p role="status">{engineMsg}</p>{/if}
      {#if confirmRemove}
        <p class="note">
          Removing it deletes Portside's Linux system, <strong>including the sites and databases inside it</strong>.
          Sites in your own folders are kept. This can't be undone.
        </p>
        <p class="row">
          <button class="btn" onclick={() => (confirmRemove = false)} disabled={engineBusy}>Cancel</button>
          <button class="btn btn-danger" onclick={() => engineOff(true)} disabled={engineBusy}>
            {engineBusy ? "Removing…" : "Remove it and its sites"}
          </button>
        </p>
      {:else}
        <p class="row">
          <button class="btn" onclick={() => engineOff(false)} disabled={engineBusy}>Turn off</button>
          <button class="btn" onclick={() => (confirmRemove = true)} disabled={engineBusy}>Remove…</button>
        </p>
      {/if}
    </section>
  {/if}

  <section class="card pad">
    <h2>Folders kept in sync</h2>
    {#if settings.watchedFolders.length}
      <p class="muted">Sites added to these folders appear by themselves, and sites whose folder is gone leave the list. Nothing is started or deleted.</p>
      <ul class="watched">
        {#each settings.watchedFolders as folder (folder)}
          <li>
            <span class="mono">{folder}</span>
            <button class="btn" onclick={() => update({ watchedFolders: settings.watchedFolders.filter((f) => f !== folder) })}>Stop syncing</button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted">None yet. Use Add folder on the Sites page and tick "Keep in sync".</p>
    {/if}
  </section>

  <section class="card pad">
    <h2>Setup</h2>
    <p class="muted">Go through first-run setup again: essentials, sites folder and platforms.</p>
    <p><button class="btn" onclick={() => update({ onboarded: false })}>Run setup again</button></p>
  </section>

  <section class="card pad">
    <h2>Updates</h2>
    <label class="check">
      <input type="checkbox" checked={settings.checkUpdatesOnLaunch} onchange={(e) => update({ checkUpdatesOnLaunch: e.currentTarget.checked }, e.currentTarget)} />
      Check for updates when Portside starts
    </label>
    <p><button class="btn" onclick={onCheckUpdates}>Check now</button></p>
  </section>

  <section class="card pad">
    <h2>Diagnostics</h2>
    <p class="muted">
      Portside keeps a log of what it does{info.build === "development" ? " (full detail in development builds)" : ""}.
      If something goes wrong, save the diagnostics and send the file with your report. They contain no passwords.
    </p>
    <p class="mono selectable small">{info.logDir}</p>
    <p class="row">
      <button class="btn" onclick={copyDiagnostics} disabled={copying}>{copying ? "Collecting…" : "Save diagnostics"}</button>
      <button class="btn" onclick={() => api.openLogsFolder().catch((e) => (message = { kind: "error", text: errorMessage(e) }))}>Open logs folder</button>
      <button class="btn" onclick={reportProblem} title="Opens a new report on GitHub in your browser">Report a problem…</button>
    </p>
    {#if diagSaved}<p class="small selectable" role="status">{diagSaved}</p>{/if}
    <label class="check">
      <input
        type="checkbox"
        checked={settings.sandboxDdev ?? info.build === "development"}
        onchange={(e) => update({ sandboxDdev: e.currentTarget.checked }, e.currentTarget)}
      />
      Keep Portside's DDEV settings and sites separate from my own DDEV setup
    </label>
    <p class="muted small">
      {info.sandbox ? "On now." : "Off now."} Changes take effect after restarting Portside. On by default in development builds.
    </p>
  </section>

  {#if settings.mode === "pro"}
    <CustomActionsSettings />
  {/if}

  <SyncSettings {onChange} />

  <section class="card pad">
    <h2>Backup</h2>
    <p class="muted">
      Save your Portside settings to a file, or load them on another computer. Logins aren't included, and loading keeps
      this computer's folders and DDEV location.
    </p>
    <p class="row">
      <button class="btn" onclick={exportSettings}>Export settings…</button>
      <button class="btn" onclick={importSettings}>Import settings…</button>
    </p>
  </section>
</div>

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--ps-space-3);
    flex-wrap: wrap;
  }
  .search {
    width: min(280px, 100%);
  }
  .view {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-4);
    max-width: 760px;
  }
  h1 {
    font-size: var(--ps-font-size-xl);
  }
  h2 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-3);
  }
  .small {
    font-size: var(--ps-font-size-sm);
  }
  .pad {
    padding: var(--ps-space-4) var(--ps-space-5);
  }
  fieldset {
    border: 0;
    padding: 0;
    margin: var(--ps-space-3) 0 0;
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-2);
  }
  legend {
    margin-bottom: var(--ps-space-2);
    padding: 0;
  }
  .check,
  .radio {
    display: flex;
    gap: var(--ps-space-2);
    align-items: center;
    padding: 4px 0;
  }
  .hint {
    font-size: var(--ps-font-size-sm);
    margin: var(--ps-space-1) 0 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-2);
  }
  .kits {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .kits li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: var(--ps-space-2) 0;
    border-bottom: 1px solid var(--ps-border);
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: var(--ps-space-3);
  }
  .swatch {
    display: flex;
    align-items: center;
    gap: var(--ps-space-1);
  }
  .dot {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    display: inline-block;
  }
  /* Fixed preview colours: each swatch shows its own accent, not the current one. */
  .dot[data-accent-preview="blue"] {
    background: var(--ps-swatch-blue);
  }
  .dot[data-accent-preview="green"] {
    background: var(--ps-swatch-green);
  }
  .dot[data-accent-preview="orange"] {
    background: var(--ps-swatch-orange);
  }
  .dot[data-accent-preview="pink"] {
    background: var(--ps-swatch-pink);
  }
  .dot[data-accent-preview="purple"] {
    background: var(--ps-swatch-purple);
  }
  .dot[data-accent-preview="slate"] {
    background: var(--ps-swatch-slate);
  }
  details summary {
    cursor: pointer;
    margin: var(--ps-space-2) 0;
  }
  .css {
    width: 100%;
    font: inherit;
    font-family: var(--ps-font-mono);
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: var(--ps-space-3);
  }
  .field select {
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
    font: inherit;
  }
  .field input {
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .path {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .row {
    display: flex;
    gap: var(--ps-space-2);
  }
  .message {
    margin: 0;
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
  }
  .message.ok {
    background: var(--ps-accent-soft);
  }
  .message.error {
    background: var(--ps-error-bg);
    color: var(--ps-error);
  }
  .watched {
    list-style: none;
    padding: 0;
    display: grid;
    gap: var(--ps-space-2);
  }
  .watched li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--ps-space-3);
  }
  .watched .mono {
    overflow-wrap: anywhere;
  }
  .note {
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-warning-bg);
  }
</style>
