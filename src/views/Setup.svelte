<script lang="ts">
  import { onMount } from "svelte";
  import { open as pickFolder } from "@tauri-apps/plugin-dialog";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import {
    api,
    errorMessage,
    type Check,
    type InstalledApp,
    type PackEntry,
    type Recommendation,
    type Settings,
    type Usage,
  } from "../lib/api";
  import { fixer } from "../lib/fixes.svelte";

  // First-run setup. Every step can be skipped; nothing here is required
  // to use Portside, and it can be run again from Settings.
  let {
    settings,
    os,
    trayAvailable,
    onDone,
  }: {
    settings: Settings;
    os: string;
    trayAvailable: boolean;
    onDone: (settings: Settings, createSite: boolean) => void;
  } = $props();

  const steps = ["Welcome", "Essentials", "Sites folder", "Platforms", "Preferences", "Done"] as const;
  let step = $state(0);
  let error = $state<string | null>(null);

  // Essentials
  let checks = $state<Check[]>([]);
  let usage = $state<Usage>("unknown");
  let rec = $state<Recommendation | null>(null);
  const check = (id: string) => checks.find((c) => c.id === id);
  const ddev = $derived(check("ddev"));
  const engine = $derived(check("engine"));
  const https = $derived(check("https"));
  // OS settings that block everything else; shown first.
  const system = $derived(checks.filter((c) => c.id.startsWith("system-") && c.level !== "ok"));
  let fixingSystem = $state<string | null>(null);
  async function fixSystem(c: Check) {
    if (!c.fix) return;
    fixingSystem = c.id;
    try {
      await fixer.run(c.fix);
      await runChecks();
    } finally {
      fixingSystem = null;
    }
  }
  // "Set up everything": runs each fix in order, re-checking between steps.
  let autoStep = $state<string | null>(null);
  let autoNote = $state<string | null>(null);
  const RESUME_KEY = "portside-setup-resume";
  const canAuto = $derived(
    [...system, ddev, engine, https].some((c) => c && c.level !== "ok" && c.fix && c.fix !== "open-health"),
  );
  async function setupAll() {
    autoNote = null;
    try {
      localStorage.setItem(RESUME_KEY, "1");
    } catch {
      // Resuming after a restart is a convenience only.
    }
    try {
      for (const c of system) {
        if (!c.fix) continue;
        autoStep = c.fixLabel ?? c.title;
        await fixer.run(c.fix);
        await runChecks();
        if (system.length) {
          autoNote =
            "Windows needs a restart to finish this. Restart, then open Portside: setup carries on from here.";
          return;
        }
      }
      if (ddev?.fix === "install-ddev") {
        autoStep = "Installing DDEV";
        await fixer.installDdev();
        await runChecks();
      }
      if (engine && engine.level !== "ok" && engine.fix) {
        autoStep = engine.fixLabel ?? "Setting up Docker";
        if (engine.fix === "install-built-in-engine") await fixer.installEngine();
        else if (engine.fix === "start-engine") await fixer.startEngine();
        else await fixer.run(engine.fix);
        await runChecks();
      }
      if (https?.fix === "trust-https") {
        autoStep = "Trusting HTTPS";
        await fixer.run("trust-https");
        await runChecks();
      }
      if (engine && engine.level !== "ok" && !engine.fix) {
        autoNote = "Choose a container engine below to finish. Portside finds it by itself once it's installed.";
      }
    } finally {
      autoStep = null;
      try {
        localStorage.removeItem(RESUME_KEY);
      } catch {
        // See above.
      }
    }
  }
  const essentialsOk = $derived(
    ddev?.level === "ok" && engine?.level === "ok" && !system.some((c) => c.level === "problem"),
  );

  async function runChecks() {
    try {
      checks = await api.runDoctor();
      rec = await api.engineRecommendation(usage);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  // Sites folder
  let folder = $state("");

  async function changeFolder() {
    const picked = await pickFolder({ directory: true, multiple: false, defaultPath: folder || undefined });
    if (typeof picked === "string") folder = picked;
  }

  // Platforms
  let packs = $state<PackEntry[]>([]);
  const platformPacks = $derived(
    packs
      .filter((p) => p.manifest && p.manifest.starters.length > 0 && p.problems.length === 0)
      .sort((a, b) => (a.manifest?.name ?? "").localeCompare(b.manifest?.name ?? "")),
  );

  async function togglePack(pack: PackEntry, on: boolean) {
    try {
      packs = await api.setPackEnabled(pack.folder, on);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  // Preferences (all optional; "Skip" keeps the defaults).
  // svelte-ignore state_referenced_locally
  let mode = $state<"simple" | "pro">(settings.mode ?? "simple");
  // svelte-ignore state_referenced_locally
  let theme = $state<Settings["theme"]>(settings.theme);
  // svelte-ignore state_referenced_locally
  let domain = $state(settings.siteDomain ?? "");
  // svelte-ignore state_referenced_locally
  let browser = $state(settings.browser ?? "");
  // svelte-ignore state_referenced_locally
  let editor = $state(settings.editor ?? "");
  // svelte-ignore state_referenced_locally
  let keepRunning = $state(settings.closeBehaviour === "keep-running");
  // svelte-ignore state_referenced_locally
  let checkUpdates = $state(settings.checkUpdatesOnLaunch);
  let prefsChosen = $state(false);
  let helperBusy = $state(false);

  // An ending other than ddev.site needs a hosts line for every new site.
  // Ask once now (macOS and Linux) so new sites never ask again.
  async function continuePrefs() {
    prefsChosen = true;
    if (cleanDomain && cleanDomain !== "ddev.site" && os !== "windows") {
      helperBusy = true;
      try {
        await api.applyFix("install-hosts-helper");
      } catch {
        // Not required: each new address then asks for the password instead.
      } finally {
        helperBusy = false;
      }
    }
    next();
  }
  let apps = $state<{ browsers: InstalledApp[]; editors: InstalledApp[] }>({ browsers: [], editors: [] });
  const cleanDomain = $derived(domain.trim().toLowerCase().replace(/^\.+/, ""));
  const domainOk = $derived(!cleanDomain || /^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*$/.test(cleanDomain));
  $effect(() => {
    if (step === 4 && !apps.browsers.length && !apps.editors.length) {
      api.installedApps().then((a) => (apps = a)).catch(() => {});
    }
  });

  async function finish(createSite: boolean) {
    try {
      const fresh = await api.getSettings();
      const saved = await api.updateSettings({
        ...fresh,
        onboarded: true,
        sitesFolder: folder || null,
        ...(prefsChosen
          ? {
              mode,
              theme,
              siteDomain: cleanDomain && cleanDomain !== "ddev.site" ? cleanDomain : null,
              browser: browser || null,
              editor: editor || null,
              closeBehaviour: trayAvailable ? (keepRunning ? "keep-running" : "quit") : fresh.closeBehaviour,
              checkUpdatesOnLaunch: checkUpdates,
            }
          : {}),
      });
      onDone(saved, createSite);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  function next() {
    error = null;
    step = Math.min(step + 1, steps.length - 1);
  }

  // Re-check essentials while that step is open, so installing or starting
  // Docker outside Portside shows up by itself.
  $effect(() => {
    if (step !== 1) return;
    runChecks();
    const t = setInterval(runChecks, 8000);
    return () => clearInterval(t);
  });

  onMount(async () => {
    let resume = false;
    try {
      resume = localStorage.getItem(RESUME_KEY) === "1";
    } catch {
      // No storage: start from the beginning.
    }
    if (resume) {
      step = 1;
      await runChecks();
      setupAll();
    }
    folder = settings.sitesFolder || (await api.sitesFolder());
    packs = await api.listPacks().catch(() => []);
  });

  const levelText = { ok: "Ready", warning: "Optional", problem: "Needed", skipped: "Not checked" } as const;
</script>

<div class="setup">
  <div class="panel card">
    <ol class="progress" aria-label="Setup steps">
      {#each steps as label, i (label)}
        <li class={{ current: i === step, done: i < step }} aria-current={i === step ? "step" : undefined}>
          <span class="visually-hidden">{i < step ? "Done: " : ""}</span>{label}
        </li>
      {/each}
    </ol>

    {#if step === 0}
      <h1>Welcome to Portside</h1>
      <p class="lead">Run websites on your own computer, with no terminal and no fuss.</p>
      <p class="muted">
        This takes a couple of minutes. Portside checks what's installed, sets up anything missing, and asks where your
        sites should live. You can skip any step and come back later from Settings.
      </p>
      <div class="buttons">
        <button class="btn btn-ghost" onclick={() => finish(false)}>Skip setup</button>
        <button class="btn btn-primary" onclick={next}>Get started</button>
      </div>
    {:else if step === 1}
      <h1>Essentials</h1>
      <p class="muted">Portside needs DDEV and a container engine (Docker) to run your sites.</p>
      {#if canAuto || autoStep}
        <div class="auto">
          <button class="btn btn-primary" onclick={setupAll} disabled={autoStep !== null}>
            {autoStep ? `${autoStep}…` : "Set up everything for me"}
          </button>
          <span class="muted small">Installs and starts what's missing, one step at a time. Windows may ask for permission.</span>
        </div>
      {/if}
      {#if autoNote}<p class="note small" role="status">{autoNote}</p>{/if}

      {#if system.length}
        <div class="first card" role="alert">
          <strong>Do this first</strong>
          <p class="muted small">Your computer needs a setting changed before any container engine can run.</p>
          <ul class="rows">
            {#each system as c (c.id)}
              <li>
                <span class={["level", `lvl-${c.level}`]}>{levelText[c.level]}</span>
                <div class="body">
                  <strong>{c.title}</strong>
                  <p>{c.detail}</p>
                  {#if c.steps.length}
                    <ol class="steps">
                      {#each c.steps as s, i (i)}<li>{s}</li>{/each}
                    </ol>
                  {/if}
                </div>
                {#if c.fix && c.fixLabel}
                  <button class="btn btn-primary" onclick={() => fixSystem(c)} disabled={fixingSystem === c.id}>
                    {fixingSystem === c.id ? "Working…" : c.fixLabel}
                  </button>
                {/if}
              </li>
            {/each}
          </ul>
        </div>
      {/if}

      <ul class="rows">
        <li>
          <span class={["level", `lvl-${ddev?.level ?? "skipped"}`]}>{ddev ? levelText[ddev.level] : "Checking"}</span>
          <div class="body">
            <strong>DDEV</strong>
            <p>{ddev?.detail ?? "Checking…"}</p>
          </div>
          {#if ddev?.fix === "install-ddev"}
            <button class="btn btn-primary" onclick={() => fixer.installDdev()} disabled={fixer.installing !== null}>
              {fixer.installing ?? ddev.fixLabel}
            </button>
          {/if}
        </li>

        <li>
          <span class={["level", `lvl-${engine?.level ?? "skipped"}`]}>{engine ? levelText[engine.level] : "Checking"}</span>
          <div class="body">
            <strong>Container engine</strong>
            {#if engine?.level === "ok"}
              <p>{engine.detail}</p>
            {:else if engine?.fix === "start-engine"}
              <p>Installed but not running.</p>
            {:else if engine?.fix === "install-docker-engine"}
              <p>Not installed yet. Portside can install Docker Engine, the lightest option on Linux, using your system's own packages. It asks for your password.</p>
            {:else if rec}
              <p>Nothing installed yet. Pick one below; Portside finds it automatically once it's installed.</p>
            {:else}
              <p>Checking…</p>
            {/if}
          </div>
          {#if engine?.fix === "start-engine"}
            <button class="btn btn-primary" onclick={() => fixer.startEngine().then(runChecks)} disabled={fixer.engineStarting}>
              {fixer.engineStarting ? "Starting…" : engine.fixLabel}
            </button>
          {:else if engine?.fix && engine.fixLabel}
            <button class="btn btn-primary" onclick={() => fixSystem(engine)} disabled={fixingSystem === engine.id}>
              {fixingSystem === engine.id ? "Installing…" : engine.fixLabel}
            </button>
          {/if}
        </li>

        {#if engine && engine.level !== "ok" && !engine.fix && rec && rec.choice !== "use-existing"}
          <li class="engine-pick">
            {#if os !== "linux" && rec.choice !== "built-in"}
            <fieldset class="usage">
              <legend>I'll mostly use it for</legend>
              {#each [["personal", "Personal projects"], ["work", "Work or clients"]] as [value, text] (value)}
                <label><input type="radio" name="usage" {value} bind:group={usage} onchange={runChecks} /> {text}</label>
              {/each}
            </fieldset>
            {/if}
            <div class="choice">
              <div>
                <strong>{rec.label}</strong> <span class="tag">Recommended</span>
                <p>{rec.reason}</p>
                <p class="muted small">{rec.note}</p>
              </div>
              {#if rec.choice === "built-in"}
                <button
                  class="btn btn-primary"
                  onclick={() => fixer.installEngine().then(runChecks)}
                  disabled={fixer.engineInstalling !== null || system.length > 0}
                  title={system.length ? "Do the step above first" : undefined}
                >
                  {fixer.engineInstalling ?? "Set it up"}
                </button>
              {:else if rec.url}
                <button class="btn btn-primary" onclick={() => rec?.url && openUrl(rec.url)}>
                  {rec.choice === "docker-engine" ? "How to install" : "Download"}
                </button>
              {/if}
            </div>
            {#each rec.alternatives as alt (alt.choice)}
              <div class="choice alt">
                <div>
                  <strong>{alt.label}</strong>
                  <p class="muted small">{alt.note}</p>
                </div>
                {#if alt.url}
                  <button class="btn" onclick={() => alt.url && openUrl(alt.url)}>Download</button>
                {/if}
              </div>
            {/each}
          </li>
        {/if}

        <li>
          <span class={["level", `lvl-${https?.level ?? "skipped"}`]}>{https ? levelText[https.level] : "Checking"}</span>
          <div class="body">
            <strong>HTTPS certificates</strong>
            <p>{https?.detail ?? "Checking…"}</p>
          </div>
          {#if https?.fix === "trust-https"}
            <button class="btn" onclick={() => fixer.run("trust-https").then(runChecks)}>{https.fixLabel}</button>
          {/if}
        </li>
      </ul>

      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="buttons">
        <button class="btn btn-ghost" onclick={runChecks}>Check again</button>
        <button class="btn btn-primary" onclick={next}>{essentialsOk ? "Continue" : "Skip for now"}</button>
      </div>
    {:else if step === 2}
      <h1>Where should your sites live?</h1>
      <p class="muted">New sites get their own folder inside this one. Sites you already have stay where they are.</p>
      <div class="folder">
        <span class="mono selectable">{folder || "…"}</span>
        <button class="btn" onclick={changeFolder}>Change…</button>
      </div>
      <div class="buttons">
        <button class="btn btn-ghost" onclick={() => (step = 1)}>Back</button>
        <button class="btn btn-primary" onclick={next}>Continue</button>
      </div>
    {:else if step === 3}
      <h1>What do you work with?</h1>
      <p class="muted">
        Switch on the platforms you use to get one-click starters and handy extras. Leave them all off if you just want
        plain sites. You can change this any time in Settings.
      </p>
      <ul class="packs">
        {#each platformPacks as pack (pack.folder)}
          <li>
            <label class="check">
              <input type="checkbox" checked={pack.enabled} onchange={(e) => togglePack(pack, e.currentTarget.checked)} />
              <span>
                <strong>{pack.manifest?.name}</strong>
                <span class="muted small">{pack.manifest?.description}</span>
              </span>
            </label>
          </li>
        {/each}
      </ul>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="buttons">
        <button class="btn btn-ghost" onclick={() => (step = 2)}>Back</button>
        <button class="btn btn-primary" onclick={next}>Continue</button>
      </div>
    {:else if step === 4}
      <h1>A few preferences</h1>
      <p class="muted">All optional. Skip this to use the defaults, and change any of it later in Settings.</p>
      <div class="prefs">
        <fieldset class="mode">
          <legend><strong>How much do you want to see?</strong></legend>
          <label class="radio">
            <input type="radio" name="mode" checked={mode === "simple"} onchange={() => (mode = "simple")} />
            <span>Simple <span class="muted small">Plain labels, details tucked away. Good if you're new to this.</span></span>
          </label>
          <label class="radio">
            <input type="radio" name="mode" checked={mode === "pro"} onchange={() => (mode = "pro")} />
            <span>Pro <span class="muted small">DDEV commands, full output and a denser layout.</span></span>
          </label>
        </fieldset>
        <fieldset class="mode">
          <legend><strong>Look</strong></legend>
          <div class="inline">
            {#each [["system", "Match my computer"], ["light", "Light"], ["dark", "Dark"]] as [value, label] (value)}
              <label class="radio"><input type="radio" name="theme" checked={theme === value} onchange={() => (theme = value as Settings["theme"])} /> {label}</label>
            {/each}
          </div>
        </fieldset>
        <label class="pref">
          <strong>Address ending for new sites</strong>
          <span class="address"><span class="mono">my-site.</span><input class="mono" bind:value={domain} placeholder="ddev.site" spellcheck="false" autocomplete="off" /></span>
          <span class="muted small">ddev.site works straight away. Others (like local or test) ask for your password once, now{os === "windows" ? ", and again for each new site" : ""}.</span>
        </label>
        <div class="pair">
          <label class="pref">
            <strong>Open sites in</strong>
            <select bind:value={browser}>
              <option value="">My default browser</option>
              {#each apps.browsers as b (b.id)}<option value={b.id}>{b.name}</option>{/each}
            </select>
          </label>
          <label class="pref">
            <strong>Code editor</strong>
            <select bind:value={editor}>
              <option value="">The first one found</option>
              {#each apps.editors as ed (ed.id)}<option value={ed.id}>{ed.name}</option>{/each}
            </select>
          </label>
        </div>
        {#if trayAvailable}
          <label class="check">
            <input type="checkbox" bind:checked={keepRunning} />
            <span>Keep Portside in the {os === "macos" ? "menu bar" : "system tray"} when I close the window</span>
          </label>
        {/if}
        <label class="check">
          <input type="checkbox" bind:checked={checkUpdates} />
          <span>Check for Portside updates when it opens</span>
        </label>
      </div>
      {#if !domainOk}<p class="error" role="alert">Use lower case letters, numbers, dashes and dots for the address ending, like local or test.</p>{/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="buttons">
        <button class="btn btn-ghost" onclick={() => (step = 3)}>Back</button>
        <button class="btn" onclick={() => ((prefsChosen = false), next())}>Skip, use defaults</button>
        <button class="btn btn-primary" disabled={!domainOk || helperBusy} onclick={continuePrefs}>{helperBusy ? "Waiting for your password…" : "Continue"}</button>
      </div>
    {:else}
      <h1>{essentialsOk ? "You're all set" : "Almost there"}</h1>
      {#if trayAvailable && settings.showTrayIcon}
        <p class="lead">Portside lives in your {os === "macos" ? "menu bar" : "system tray"} too, so your sites are a click away.</p>
      {:else}
        <p class="lead">Your sites are ready when you are.</p>
      {/if}
      {#if !essentialsOk}
        <p class="muted">Some essentials still need attention. The Health page shows what's left, with a button for each.</p>
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="buttons">
        <button class="btn" onclick={() => finish(false)}>Go to my sites</button>
        <button class="btn btn-primary" onclick={() => finish(true)}>Create my first site</button>
      </div>
    {/if}
  </div>
</div>

<style>
  .setup {
    height: 100%;
    overflow: auto;
    display: grid;
    place-items: center;
    padding: var(--ps-space-5);
  }
  .panel {
    width: min(680px, 100%);
    padding: var(--ps-space-6, 32px);
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-3);
  }
  h1 {
    font-size: 24px;
    margin: 0;
  }
  .lead {
    font-size: 16px;
    margin: 0;
  }
  p {
    margin: 0;
  }
  .small {
    font-size: var(--ps-font-size-sm);
  }
  .mode {
    border: 0;
    padding: 0;
    margin: var(--ps-space-2) 0 0;
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-2);
  }
  .mode legend {
    margin-bottom: var(--ps-space-2);
  }
  .radio {
    display: flex;
    gap: var(--ps-space-2);
    align-items: flex-start;
  }
  .radio input {
    margin-top: 3px;
  }
  .radio .small {
    display: block;
  }
  .progress {
    list-style: none;
    padding: 0;
    margin: 0 0 var(--ps-space-2);
    display: flex;
    gap: var(--ps-space-2);
    flex-wrap: wrap;
    font-size: var(--ps-font-size-sm);
  }
  .progress li {
    padding: 2px 10px;
    border-radius: 999px;
    color: var(--ps-text-muted);
    background: var(--ps-surface-2);
  }
  .progress li.done {
    color: var(--ps-running);
  }
  .progress li.current {
    background: var(--ps-accent);
    color: var(--ps-accent-contrast);
    font-weight: 600;
  }
  .rows,
  .packs {
    list-style: none;
    padding: 0;
    margin: var(--ps-space-2) 0;
    display: grid;
    gap: var(--ps-space-4);
  }
  .rows > li:not(.engine-pick) {
    display: grid;
    grid-template-columns: 92px 1fr auto;
    gap: var(--ps-space-3);
    align-items: start;
  }
  .body {
    min-width: 0;
  }
  .note {
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-warning-bg);
  }
  .auto {
    display: flex;
    align-items: center;
    gap: var(--ps-space-3);
    flex-wrap: wrap;
    margin: var(--ps-space-3) 0;
  }
  .body p {
    color: var(--ps-text-muted);
    margin-top: 2px;
    overflow-wrap: anywhere;
  }
  .level {
    font-size: var(--ps-font-size-sm);
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 999px;
    text-align: center;
    background: var(--ps-surface-2);
  }
  .lvl-ok {
    color: var(--ps-running);
  }
  .lvl-warning {
    background: var(--ps-warning-bg);
  }
  .lvl-problem {
    background: var(--ps-error-bg);
    color: var(--ps-error);
  }
  .first {
    padding: var(--ps-space-3) var(--ps-space-4);
    border-color: var(--ps-error);
    background: var(--ps-error-bg);
  }
  .first .level {
    background: var(--ps-surface);
  }
  .first .rows {
    margin-bottom: 0;
  }
  .steps {
    margin: var(--ps-space-2) 0 0;
    padding-left: var(--ps-space-5);
    display: grid;
    gap: 4px;
    font-size: var(--ps-font-size-sm);
    color: var(--ps-text);
  }
  .engine-pick {
    margin-left: calc(92px + var(--ps-space-3));
    display: grid;
    gap: var(--ps-space-2);
  }
  .usage {
    border: 0;
    padding: 0;
    margin: 0;
    display: flex;
    gap: var(--ps-space-4);
    flex-wrap: wrap;
  }
  .usage legend {
    width: 100%;
    padding: 0;
    margin-bottom: var(--ps-space-1);
  }
  .choice button {
    flex-shrink: 0;
  }
  .choice {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--ps-space-3);
    padding: var(--ps-space-3);
    border: 1px solid var(--ps-accent);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-accent-soft);
  }
  .choice.alt {
    border-color: var(--ps-border);
    background: none;
  }
  .tag {
    font-size: 11px;
    font-weight: 600;
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--ps-accent);
    color: var(--ps-accent-contrast);
  }
  .folder {
    display: flex;
    gap: var(--ps-space-3);
    align-items: center;
    padding: var(--ps-space-3);
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
  }
  .folder .mono {
    flex: 1;
    overflow-wrap: anywhere;
  }
  .check {
    display: flex;
    gap: var(--ps-space-2);
    align-items: flex-start;
  }
  .check input {
    margin-top: 3px;
  }
  .check .small {
    display: block;
  }
  .error {
    color: var(--ps-error);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--ps-space-2);
    margin-top: var(--ps-space-3);
  }
</style>
