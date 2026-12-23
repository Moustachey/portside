<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type PackSetting, type PhpLimits, type Project, type SiteConfig } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let { project, onClose }: { project: Project; onClose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let choices = $state({ phpVersions: [] as string[], webservers: [] as string[], nodeVersions: [] as string[] });
  let original = $state<SiteConfig | null>(null);
  let php = $state("");
  let webserver = $state("");
  let nodejs = $state("");
  let fqdns = $state("");
  let env = $state("");
  let error = $state<string | null>(null);
  let saving = $state(false);
  let packSettings = $state<PackSetting[]>([]);
  let packPick = $state<Record<string, string>>({});
  let xdebug = $state<boolean | null>(null);
  let debugNote = $state<{ text: string; snippet?: string } | null>(null);
  let limits = $state<PhpLimits | null>(null);
  let limitsSaved = $state("");
  let limitsNote = $state<string | null>(null);
  const limitFields: { key: keyof PhpLimits; label: string; placeholder: string }[] = [
    { key: "memoryLimit", label: "Memory limit", placeholder: "for example 512M" },
    { key: "uploadMaxFilesize", label: "Largest upload", placeholder: "for example 64M" },
    { key: "postMaxSize", label: "Largest form post", placeholder: "for example 64M" },
    { key: "maxExecutionTime", label: "Time limit (seconds)", placeholder: "for example 300" },
  ];
  const limitsChanged = $derived(!!limits && JSON.stringify(limits) !== limitsSaved);

  async function saveLimits() {
    if (!limits) return;
    error = null;
    try {
      const job = await api.setPhpLimits(project.name, limits);
      limitsSaved = JSON.stringify(limits);
      if (job) {
        jobs.add(job, `Updating the PHP limits of ${project.name}`, { project: project.name });
        dialog.close();
      } else {
        limitsNote = "Saved. They apply when the site starts.";
      }
    } catch (err) {
      error = errorMessage(err);
    }
  }

  let db = $state<{ current: string; choices: string[] } | null>(null);
  let dbPick = $state("");
  const dbLabel = (v: string) => {
    const [t, ver] = v.split(":");
    return `${t === "mysql" ? "MySQL" : t === "mariadb" ? "MariaDB" : t === "postgres" ? "PostgreSQL" : t} ${ver ?? ""}`.trim();
  };

  async function changeDatabase() {
    if (!dbPick || !db || dbPick === db.current) return;
    if (!confirm(`Move the database of ${project.name} to ${dbLabel(dbPick)}? A snapshot is taken first, so you can go back.`)) return;
    try {
      jobs.add(await api.setDatabaseVersion(project.name, dbPick), `Moving ${project.name} to ${dbLabel(dbPick)}`, {
        project: project.name,
      });
      dialog.close();
    } catch (err) {
      error = errorMessage(err);
    }
  }

  async function setupDebugging(editor: "vscode" | "phpstorm" = "vscode") {
    try {
      const r = await api.setupEditorDebugging(project.name, editor);
      const start =
        editor === "phpstorm"
          ? `In PhpStorm, press "Start Listening for PHP Debug Connections".`
          : `In your editor, start "Listen for Xdebug (DDEV)" (needs the PHP Debug extension).`;
      debugNote =
        r.result === "created"
          ? { text: `Added ${r.path}. ${start}` }
          : r.result === "present"
            ? { text: `${r.path} is already set up for DDEV.` }
            : {
                text:
                  editor === "phpstorm"
                    ? `${r.path} already exists, so Portside didn't change it. Add this inside its PhpServers component, or set up the server in PhpStorm's settings:`
                    : `${r.path} already exists, so Portside didn't change it. Add this to its "configurations":`,
                snippet: r.snippet,
              };
    } catch (err) {
      error = errorMessage(err);
    }
  }

  async function toggleXdebug(on: boolean) {
    try {
      jobs.add(await api.setXdebug(project.name, on), `Xdebug ${on ? "on" : "off"} for ${project.name}`, {
        project: project.name,
      });
      xdebug = on;
    } catch (err) {
      error = errorMessage(err);
    }
  }
  const busy = $derived(jobs.isBusy(project.name));
  const running = $derived(project.status.toLowerCase().startsWith("running"));

  const lines = (text: string) =>
    text
      .split(/[\n,]/)
      .map((l) => l.trim())
      .filter(Boolean);
  const next = $derived<SiteConfig>({ php, webserver, nodejs, fqdns: lines(fqdns).map((h) => h.toLowerCase()), env: env.split("\n").map((l) => l.trim()).filter(Boolean) });
  const changed = $derived(!!original && JSON.stringify(next) !== JSON.stringify(original));
  const newOutside = $derived(
    next.fqdns.filter((h) => !original?.fqdns.includes(h) && !h.endsWith(".ddev.site")).length > 0,
  );

  const serverLabels: Record<string, string> = { "nginx-fpm": "nginx", "apache-fpm": "Apache" };
  const withCurrent = (list: string[], v: string) => (v && !list.includes(v) ? [...list, v] : list);

  onMount(async () => {
    dialog.showModal();
    try {
      const [c, cfg] = await Promise.all([api.siteConfigChoices(), api.siteConfig(project.name)]);
      choices = {
        phpVersions: withCurrent(c.phpVersions, cfg.php),
        webservers: withCurrent(c.webservers, cfg.webserver),
        nodeVersions: withCurrent(c.nodeVersions, cfg.nodejs),
      };
      original = cfg;
      php = cfg.php;
      webserver = cfg.webserver;
      nodejs = cfg.nodejs;
      fqdns = cfg.fqdns.join("\n");
      env = cfg.env.join("\n");
      packSettings = await api.packSiteSettings(project.name).catch(() => []);
      xdebug = await api.xdebugStatus(project.name).catch(() => null);
      limits = await api.phpLimits(project.name).catch(() => null);
      db = await api.databaseVersion(project.name).catch(() => null);
      dbPick = db?.current ?? "";
      limitsSaved = JSON.stringify(limits);
    } catch (e) {
      error = errorMessage(e);
    }
  });

  async function applyPack(p: PackSetting) {
    const value = packPick[p.id] ?? "";
    if (!value) return;
    try {
      jobs.add(await api.applyPackSetting(project.name, p.id, value), `${p.label}: ${value} on ${project.name}`, {
        project: project.name,
      });
      dialog.close();
    } catch (err) {
      error = errorMessage(err);
    }
  }

  async function apply(e: SubmitEvent) {
    e.preventDefault();
    saving = true;
    error = null;
    try {
      jobs.add(await api.setSiteConfig(project.name, next), `Updating the settings of ${project.name}`, {
        project: project.name,
      });
      dialog.close();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      saving = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="cfg-title">
  <h2 id="cfg-title">Site settings <span class="muted">{project.name}</span></h2>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {#if !original}
    {#if !error}<p class="muted">Loading…</p>{/if}
  {:else}
    <form onsubmit={apply}>
      <div class="grid">
        <label class="field">
          <span>PHP version</span>
          <select bind:value={php}>
            {#each choices.phpVersions as v (v)}<option value={v}>PHP {v}{v === original.php ? " (now)" : ""}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span>Web server</span>
          <select bind:value={webserver}>
            {#each choices.webservers as w (w)}<option value={w}>{serverLabels[w] ?? w}{w === original.webserver ? " (now)" : ""}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span>Node.js</span>
          <select bind:value={nodejs}>
            {#if !original.nodejs}<option value="">DDEV's default (now)</option>{/if}
            {#each choices.nodeVersions as v (v)}<option value={v}>Node.js {v}{v === original.nodejs ? " (now)" : ""}</option>{/each}
          </select>
        </label>
      </div>

      <label class="field">
        <span>Extra addresses <span class="muted">(one per line, for example shop.local)</span></span>
        <textarea bind:value={fqdns} rows="3" spellcheck="false" autocomplete="off"></textarea>
      </label>
      {#if newOutside}
        <p class="muted small">New addresses outside ddev.site are added to your computer, which asks for your password once.</p>
      {/if}

      <label class="field">
        <span>Environment variables <span class="muted">(one per line, NAME=value)</span></span>
        <textarea bind:value={env} rows="3" spellcheck="false" autocomplete="off" class="mono"></textarea>
      </label>

      <p class="muted">
        Saved in the site's .ddev/config.yaml{running ? ", then the site restarts" : ""}. Your files and database aren't
        touched.
      </p>
      <div class="field">
        <label class="check">
          <input
            type="checkbox"
            checked={!!xdebug}
            disabled={busy || !running}
            onchange={(e) => toggleXdebug(e.currentTarget.checked)}
          />
          <span>Xdebug (step debugging) <span class="muted small">{running ? "On until the site restarts. Slows the site while on." : "Start the site to use Xdebug."}</span></span>
        </label>
        <div class="row">
          <button type="button" class="btn small-btn" onclick={() => setupDebugging("vscode")}>Set up debugging in VS Code or Cursor</button>
          <button type="button" class="btn small-btn" onclick={() => setupDebugging("phpstorm")}>Set up debugging in PhpStorm</button>
        </div>
        {#if debugNote}
          <p class="muted small" role="status">{debugNote.text}</p>
          {#if debugNote.snippet}<pre class="mono selectable snippet">{debugNote.snippet}</pre>{/if}
        {/if}
      </div>

      {#if limits}
        <fieldset class="field limits">
          <legend>PHP limits <span class="muted small">(empty: PHP's default)</span></legend>
          <div class="grid two">
            {#each limitFields as f (f.key)}
              <label class="field tight">
                <span class="small">{f.label}</span>
                <input class="mono" type="text" bind:value={limits[f.key]} placeholder={f.placeholder} spellcheck="false" autocomplete="off" />
              </label>
            {/each}
          </div>
          <div class="row end">
            <span class="muted small grow">{limitsNote ?? "Saved in .ddev/php/portside.ini."}</span>
            <button type="button" class="btn" disabled={!limitsChanged || busy} onclick={saveLimits}>Save limits</button>
          </div>
        </fieldset>
      {/if}

      {#if db}
        <div class="field">
          <label for="db-version">Database <span class="muted">(now {dbLabel(db.current)})</span></label>
          {#if db.choices.length}
            <div class="row">
              <select id="db-version" bind:value={dbPick}>
                {#each db.choices.includes(db.current) ? db.choices : [db.current, ...db.choices] as c (c)}
                  <option value={c}>{dbLabel(c)}{c === db.current ? " (now)" : ""}</option>
                {/each}
              </select>
              <button type="button" class="btn" disabled={busy || dbPick === db.current} onclick={changeDatabase}>Change</button>
            </div>
            <span class="muted small">Your data comes along. A snapshot is taken first, and the site starts if it's stopped.</span>
          {:else}
            <span class="muted small">PostgreSQL sites keep their database server.</span>
          {/if}
        </div>
      {/if}

      {#each packSettings as p (p.id)}
        <div class="field">
          <label for="pack-{p.id}">{p.label} <span class="muted">{p.current ? `(now ${p.current})` : running ? "" : "(start the site to see the current one)"}</span></label>
          <div class="row">
            <select id="pack-{p.id}" value={packPick[p.id] ?? ""} onchange={(e) => (packPick[p.id] = e.currentTarget.value)}>
              <option value="">Keep as it is</option>
              {#each p.choices as c (c)}<option value={c}>{c === "latest" ? "Latest" : c}</option>{/each}
            </select>
            <button type="button" class="btn" disabled={!packPick[p.id] || busy} onclick={() => applyPack(p)}>Change</button>
          </div>
          {#if p.hint}<span class="muted small">{p.hint}</span>{/if}
        </div>
      {/each}

      <div class="buttons">
        <button type="button" class="btn" onclick={() => dialog.close()}>Cancel</button>
        <button type="submit" class="btn btn-primary" disabled={!changed || busy || saving}>{saving ? "Saving…" : "Apply"}</button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 48px));
    overflow: auto;
    max-height: calc(100vh - 48px);
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius);
    background: var(--ps-surface);
    color: var(--ps-text);
    padding: var(--ps-space-5);
    box-shadow: var(--ps-shadow);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 35%);
  }
  h2 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-3);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--ps-space-3);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-1);
    margin-bottom: var(--ps-space-3);
  }
  select,
  input,
  textarea {
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  textarea {
    resize: vertical;
  }
  .small-btn {
    align-self: flex-start;
    margin-top: var(--ps-space-1);
  }
  .snippet {
    margin: 0;
    padding: var(--ps-space-2);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface-2);
    font-size: var(--ps-font-size-sm);
    overflow: auto;
  }
  .check {
    display: flex;
    gap: var(--ps-space-2);
    align-items: flex-start;
  }
  .check .small {
    display: block;
  }
  .row {
    display: flex;
    gap: var(--ps-space-2);
  }
  .row select {
    flex: 1;
  }
  .grid.two {
    grid-template-columns: repeat(2, 1fr);
  }
  .limits {
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    padding: var(--ps-space-3);
  }
  .tight {
    margin-bottom: 0;
  }
  .end {
    align-items: center;
    margin-top: var(--ps-space-2);
  }
  .grow {
    flex: 1;
  }
  .mono {
    font-family: var(--ps-font-mono);
  }
  p {
    margin: 0 0 var(--ps-space-2);
  }
  .small {
    font-size: var(--ps-font-size-sm);
  }
  .warn {
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-error-bg);
    color: var(--ps-error);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--ps-space-2);
    margin-top: var(--ps-space-4);
  }
</style>
