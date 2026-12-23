<script lang="ts">
  import { onMount } from "svelte";
  import { save, open as pickFile } from "@tauri-apps/plugin-dialog";
  import { api, errorMessage, type InstalledApp, type Project, type SiteDetails } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";
  import { copyText } from "../lib/clipboard";

  let { project, onClose }: { project: Project; onClose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let details = $state<SiteDetails | null>(null);
  let error = $state<string | null>(null);
  let importFile = $state<string | null>(null);
  let saveFirst = $state(true);
  let copied = $state<string | null>(null);
  let dbApps = $state<InstalledApp[]>([]);
  async function openIn(a: InstalledApp) {
    try {
      await api.openDbApp(project.name, a.id);
    } catch (e) {
      error = errorMessage(e);
    }
  }
  async function openWeb(tool: "adminer" | "phpmyadmin", label: string) {
    try {
      jobs.add(await api.openDbWeb(project.name, tool), `Opening ${label} for ${project.name}`, { project: project.name });
    } catch (e) {
      error = errorMessage(e);
    }
  }
  const busy = $derived(jobs.isBusy(project.name));
  const running = $derived(project.status.toLowerCase().startsWith("running"));

  async function copy(text: string) {
    if (await copyText(text)) {
      copied = text;
      setTimeout(() => (copied = null), 1500);
    }
  }

  async function exportDb() {
    const file = await save({
      defaultPath: `${project.name}.sql.gz`,
      filters: [{ name: "Database export", extensions: ["gz", "sql"] }],
    });
    if (!file) return;
    try {
      jobs.add(await api.exportDatabase(project.name, file), `Exporting the database of ${project.name}`, {
        project: project.name,
      });
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function chooseImport() {
    const file = await pickFile({
      multiple: false,
      directory: false,
      filters: [{ name: "Database file", extensions: ["sql", "gz", "zip", "tar", "tgz", "bz2", "xz"] }],
    });
    if (typeof file === "string") importFile = file;
  }

  async function importDb() {
    if (!importFile) return;
    try {
      jobs.add(await api.importDatabase(project.name, importFile, saveFirst), `Importing a database into ${project.name}`, {
        project: project.name,
      });
      importFile = null;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  onMount(async () => {
    dialog.showModal();
    try {
      details = await api.siteDetails(project.name);
      dbApps = await api.dbApps().catch(() => []);
    } catch (e) {
      error = errorMessage(e);
    }
  });
</script>

{#snippet value(label: string, v: string)}
  <dt>{label}</dt>
  <dd>
    <span class="mono selectable">{v}</span>
    <button class="btn btn-ghost small" onclick={() => copy(v)} aria-label="Copy {label}">{copied === v ? "Copied" : "Copy"}</button>
  </dd>
{/snippet}

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="db-title">
  <h2 id="db-title">Database <span class="muted">{project.name}</span></h2>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}

  {#if details && !details.database}
    <p>This site doesn't use a database.</p>
  {:else}
    <section>
      <h3>Connect from a database app</h3>
      {#if details && details.dbPort}
        <dl>
          {@render value("Host", "127.0.0.1")}
          {@render value("Port", details.dbPort)}
          {@render value("User", details.dbUser)}
          {@render value("Password", details.dbPassword)}
          {@render value("Database", details.dbName)}
        </dl>
        <p class="muted small">{details.database}. The port can change each time the site starts.</p>
        <div class="actions start">
          {#each dbApps as a (a.id)}
            <button class="btn" onclick={() => openIn(a)}>Open in {a.name}</button>
          {/each}
          <button class="btn" disabled={busy} onclick={() => openWeb("adminer", "Adminer")}>Open in Adminer</button>
          <button class="btn" disabled={busy} onclick={() => openWeb("phpmyadmin", "phpMyAdmin")}>Open in phpMyAdmin</button>
        </div>
        <p class="muted small">Adminer and phpMyAdmin open in your browser. The first time, Portside adds DDEV's official add-on for it to the site.</p>
      {:else if details}
        <p class="muted">Start the site to see how to connect.</p>
      {:else}
        <p class="muted">Loading…</p>
      {/if}
    </section>

    <section>
      <h3>Export</h3>
      <p class="muted">Save a copy of the database as a file, for a backup or to move it elsewhere.</p>
      <button class="btn" onclick={exportDb} disabled={busy}>Export to a file…</button>
    </section>

    <section>
      <h3>Import</h3>
      <p class="muted">Replace this site's database with one from a file (.sql, .sql.gz, .zip and similar).</p>
      {#if importFile}
        <div class="confirm" role="alert">
          <p>Replace the database of {project.name} with <span class="mono selectable">{importFile}</span>?</p>
          <label class="check"><input type="checkbox" bind:checked={saveFirst} /> Take a snapshot of the current database first</label>
          <div class="actions">
            <button class="btn" onclick={() => (importFile = null)}>Cancel</button>
            <button class="btn btn-danger" onclick={importDb} disabled={busy}>Replace the database</button>
          </div>
        </div>
      {:else}
        <button class="btn" onclick={chooseImport} disabled={busy}>Choose a file…</button>
      {/if}
      {#if !running}<p class="muted small">The site starts first if it isn't running.</p>{/if}
    </section>
  {/if}

  <div class="buttons">
    <button class="btn" onclick={() => dialog.close()}>Close</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 48px));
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
  h3 {
    font-size: var(--ps-font-size);
    margin: var(--ps-space-4) 0 var(--ps-space-2);
  }
  p {
    margin: 0 0 var(--ps-space-2);
  }
  dl {
    display: grid;
    grid-template-columns: 90px 1fr;
    gap: var(--ps-space-1) var(--ps-space-3);
    margin: 0 0 var(--ps-space-2);
  }
  dt {
    color: var(--ps-text-muted);
  }
  dd {
    margin: 0;
    display: flex;
    gap: var(--ps-space-2);
    align-items: center;
  }
  .small {
    font-size: var(--ps-font-size-sm);
  }
  .btn.small {
    padding: 2px 8px;
  }
  .confirm {
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface-2);
  }
  .check {
    display: flex;
    gap: var(--ps-space-2);
    align-items: center;
    margin-bottom: var(--ps-space-2);
  }
  .actions {
    display: flex;
    gap: var(--ps-space-2);
    justify-content: flex-end;
  }
  .actions.start {
    justify-content: flex-start;
    flex-wrap: wrap;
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
    margin-top: var(--ps-space-4);
  }
</style>
