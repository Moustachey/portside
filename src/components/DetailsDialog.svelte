<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type InstalledApp, type Project, type SiteDetails } from "../lib/api";
  import { copyText } from "../lib/clipboard";
  import Term from "./Term.svelte";

  let { project, onClose, onError }: { project: Project; onClose: () => void; onError: (msg: string) => void } =
    $props();

  let dialog: HTMLDialogElement;
  let details = $state<SiteDetails | null>(null);
  let error = $state<string | null>(null);
  let browsers = $state<InstalledApp[]>([]);
  let siteBrowser = $state("");
  let copied = $state<string | null>(null);

  function size(bytes: number) {
    if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
    if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
    return `${(bytes / 1024 / 1024 / 1024).toFixed(1)} GB`;
  }

  async function copy(text: string) {
    if (await copyText(text)) {
      copied = text;
      setTimeout(() => (copied = null), 1500);
    }
  }

  async function openFolder() {
    try {
      await api.openProjectFolder(project.name);
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  async function chooseBrowser(id: string) {
    try {
      await api.setSiteBrowser(project.name, id || null);
      siteBrowser = id;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  onMount(async () => {
    dialog.showModal();
    try {
      const [d, apps, settings] = await Promise.all([
        api.siteDetails(project.name),
        api.installedApps(),
        api.getSettings(),
      ]);
      details = d;
      browsers = apps.browsers;
      siteBrowser = settings.siteBrowsers[project.name] ?? "";
    } catch (e) {
      error = errorMessage(e);
    }
  });
</script>

{#snippet path(value: string)}
  <span class="value mono selectable">{value}</span>
  <button class="btn btn-ghost small" onclick={() => copy(value)} aria-label="Copy {value}">
    {copied === value ? "Copied" : "Copy"}
  </button>
{/snippet}

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="details-title">
  <h2 id="details-title">Where's my stuff? <span class="muted">{project.name}</span></h2>

  {#if error}
    <p class="warn" role="alert">{error}</p>
  {:else if !details}
    <p class="muted">Looking…</p>
  {:else}
    <figure class="map" aria-label="How your site works">
      <ol>
        <li>
          <strong>Your browser</strong>
          <span class="small muted">asks for {details.urls[0]?.replace(/^https?:\/\//, "") ?? "the site"}</span>
        </li>
        <li>
          <strong>{details.webserver.startsWith("apache") ? "Apache" : "nginx"}</strong>
          <span class="small muted">the web server, reads your files</span>
        </li>
        <li>
          <strong>PHP {details.phpVersion}</strong>
          <span class="small muted">runs your code</span>
        </li>
        {#if details.database}
          <li>
            <strong>{details.database}</strong>
            <span class="small muted">stores the content</span>
          </li>
        {/if}
      </ol>
      <figcaption class="small muted">
        Your files stay in your folder on this computer. The web server, PHP and the database run in Docker <Term word="container">containers</Term> <Term word="ddev">DDEV</Term>
        makes for this site; the database's data lives in a Docker <Term word="volume">volume</Term>, so it survives when the site stops.
      </figcaption>
    </figure>
    <dl>
      <dt>Files</dt>
      <dd>
        <div class="line">{@render path(details.folder)}<button class="btn small" onclick={openFolder}>Open</button></div>
        <p class="muted">Your code and uploads. Back this folder up like any other.</p>
        {#if details.docroot}
          <p class="muted">The web server serves the <span class="mono">{details.docroot}</span> folder inside it.</p>
        {/if}
      </dd>

      <dt>Database</dt>
      <dd>
        {#if details.database}
          <p>
            {details.database}, kept by Docker{details.databaseVolume ? " in the volume " : ", not in the site folder."}
            {#if details.databaseVolume}<span class="mono selectable">{details.databaseVolume}</span>, not in the site folder.{/if}
          </p>
          <p class="muted">To keep a copy with your files, take a snapshot. Removing a site from DDEV deletes its database.</p>
        {:else}
          <p>This site doesn't use a database.</p>
        {/if}
      </dd>

      <dt>Snapshots</dt>
      <dd>
        <div class="line">{@render path(details.snapshotsFolder)}</div>
        {#if details.snapshots.length}
          <p class="muted">
            {details.snapshots.length} {details.snapshots.length === 1 ? "snapshot" : "snapshots"}, {size(details.snapshotsBytes)}.
            Newest: <span class="mono">{details.snapshots[0]}</span>
          </p>
        {:else}
          <p class="muted">No snapshots yet.</p>
        {/if}
      </dd>

      <dt>Settings</dt>
      <dd>
        <div class="line">{@render path(details.configFile)}</div>
        <p class="muted">
          DDEV's settings for this site{details.phpVersion ? `: PHP ${details.phpVersion}` : ""}{details.webserver ? `, ${details.webserver}` : ""}.
        </p>
      </dd>

      {#if details.urls.length}
        <dt>Addresses</dt>
        <dd>
          {#each details.urls as u (u)}
            <div class="line">{@render path(u)}</div>
          {/each}
        </dd>
      {/if}

      {#if details.mailUrl}
        <dt>Mail</dt>
        <dd>
          <p>Every email this site sends is caught locally. None of it reaches real inboxes. Read it with the Mail button.</p>
        </dd>
      {/if}

      <dt><label for="site-browser">Browser</label></dt>
      <dd>
        <select id="site-browser" value={siteBrowser} onchange={(e) => chooseBrowser(e.currentTarget.value)}>
          <option value="">Same as Settings</option>
          {#each browsers as b (b.id)}
            <option value={b.id}>{b.name}</option>
          {/each}
        </select>
        <p class="muted">The browser Open site and Admin use for this site.</p>
      </dd>
    </dl>
  {/if}

  <div class="buttons">
    <button class="btn btn-primary" onclick={() => dialog.close()}>Close</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(640px, calc(100vw - 48px));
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
  .map {
    margin: 0 0 var(--ps-space-4);
  }
  .map ol {
    list-style: none;
    margin: 0 0 var(--ps-space-2);
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: var(--ps-space-2);
    align-items: stretch;
  }
  .map li {
    flex: 1 1 110px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--ps-space-2) var(--ps-space-3);
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface-2);
    position: relative;
    overflow-wrap: anywhere;
  }
  .map li + li::before {
    content: "→";
    position: absolute;
    left: calc(-1 * var(--ps-space-2) - 2px);
    top: 50%;
    transform: translate(-25%, -50%);
    color: var(--ps-text-muted);
    font-size: 12px;
  }
  dl {
    display: grid;
    grid-template-columns: 110px 1fr;
    gap: var(--ps-space-3) var(--ps-space-4);
    margin: 0;
  }
  dt {
    font-weight: 600;
  }
  dd {
    margin: 0;
    min-width: 0;
  }
  dd p {
    margin: 0 0 var(--ps-space-1);
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--ps-space-2);
    margin-bottom: var(--ps-space-1);
  }
  .value {
    overflow-wrap: anywhere;
    flex: 1;
    font-size: var(--ps-font-size-sm);
  }
  .small {
    padding: 2px 8px;
    font-size: var(--ps-font-size-sm);
  }
  select {
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
    margin-bottom: var(--ps-space-1);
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
