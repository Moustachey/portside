<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type FlightPlan, type Parity, type ParityRow, type Project, type Server, type SpeedReport } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let { project, onClose }: { project: Project; onClose: () => void } = $props();

  type Env = { name: string; can: string[] };
  let dialog: HTMLDialogElement;
  let envs = $state<Env[] | null>(null);
  let error = $state<string | null>(null);
  let pushing = $state<{ env: string; what: "db" | "files" | "both" } | null>(null);
  let typed = $state("");

  const busy = $derived(jobs.isBusy(project.name));
  const running = $derived(project.status.toLowerCase().startsWith("running"));
  const has = (e: Env, part: string, verb: string) => e.can.includes(`${part}-${verb}`);
  const whatLabel = { db: "database", files: "files", both: "database and files" };

  // SSH servers the site's files can be uploaded to.
  let servers = $state<Server[]>([]);
  let adding = $state(false);
  let form = $state<Server>({ name: "live", host: "", user: "", port: 22, path: "", url: "" });
  let editingServer = $state(false);

  function editServer(srv: Server) {
    form = { ...srv, url: srv.url ?? "" };
    editingServer = true;
    adding = true;
  }

  // Speed: the same pages here and live.
  let speed = $state<{ server: string; paths: string; report: SpeedReport | null; checking: boolean } | null>(null);
  async function runSpeed() {
    if (!speed) return;
    error = null;
    speed.checking = true;
    speed.report = null;
    try {
      const paths = speed.paths.split(/\s+/).filter(Boolean);
      const report = await api.speedCompare(project.name, speed.server, paths);
      if (speed) speed.report = report;
    } catch (err) {
      error = errorMessage(err);
    } finally {
      if (speed) speed.checking = false;
    }
  }
  const ms = (v: number | null) => (v === null ? "No answer" : v >= 1000 ? `${(v / 1000).toFixed(1)} s` : `${v} ms`);

  async function saveServer(e: SubmitEvent) {
    e.preventDefault();
    error = null;
    try {
      servers = await api.serverSave(project.name, { ...form, port: Number(form.port) || 22, url: form.url.trim() });
      adding = false;
      editingServer = false;
    } catch (err) {
      error = errorMessage(err);
    }
  }

  async function removeServer(name: string) {
    if (!confirm(`Forget the server ${name}? Nothing on the server changes.`)) return;
    servers = await api.serverRemove(project.name, name).catch(() => servers);
  }

  // A server action in progress: checking, then the flight plan.
  type Flight = { server: string; down: boolean; plan: FlightPlan | null; checking: boolean };
  let flight = $state<Flight | null>(null);
  let pullFiles = $state(true);
  let pullDb = $state(true);
  let backupsFor = $state<{ server: string; list: string[] } | null>(null);
  let restoring = $state<string | null>(null);
  let restoreTyped = $state("");

  async function plan(server: string, down: boolean) {
    error = null;
    flight = { server, down, plan: null, checking: true };
    try {
      const p = await api.serverPlan(project.name, server, down);
      if (flight) flight = { ...flight, plan: p, checking: false };
    } catch (err) {
      error = errorMessage(err);
      flight = null;
    }
  }

  async function go() {
    if (!flight) return;
    error = null;
    try {
      const job = flight.down
        ? await api.serverPull(project.name, flight.server, pullFiles, pullDb)
        : await api.serverUpload(project.name, flight.server, false);
      jobs.add(job, flight.down ? `Copying from ${flight.server} into ${project.name}` : `Uploading ${project.name} to ${flight.server}`, {
        project: project.name,
      });
      dialog.close();
    } catch (err) {
      error = errorMessage(err);
    }
  }

  async function showBackups(server: string) {
    backupsFor = { server, list: (await api.serverBackups(project.name, server).catch(() => [])).slice().reverse() };
  }

  async function rollback() {
    if (!backupsFor || !restoring) return;
    error = null;
    try {
      jobs.add(await api.serverRollback(project.name, backupsFor.server, restoring, restoreTyped.trim()), `Restoring ${backupsFor.server} from its backup`, {
        project: project.name,
      });
      dialog.close();
    } catch (err) {
      error = errorMessage(err);
    }
  }

  // Parity check: how the site compares with a server.
  let parity = $state<{ server: string; data: Parity | null } | null>(null);
  async function compare(server: string) {
    error = null;
    parity = { server, data: null };
    try {
      const data = await api.serverParity(project.name, server);
      if (parity) parity = { server, data };
    } catch (err) {
      error = errorMessage(err);
      parity = null;
    }
  }
  async function match(row: ParityRow) {
    if (!row.fix || !row.value) return;
    error = null;
    try {
      let job;
      if (row.fix === "database") {
        job = await api.setDatabaseVersion(project.name, row.value);
      } else {
        const cfg = await api.siteConfig(project.name);
        job = await api.setSiteConfig(project.name, row.fix === "php" ? { ...cfg, php: row.value } : { ...cfg, webserver: row.value });
      }
      jobs.add(job, `Matching ${row.what.toLowerCase()} on ${project.name} to ${parity?.server}`, { project: project.name });
      dialog.close();
    } catch (err) {
      error = errorMessage(err);
    }
  }

  const stampLabel = (s: string) => `${s.slice(6, 8)}/${s.slice(4, 6)}/${s.slice(0, 4)} ${s.slice(9, 11)}:${s.slice(11, 13)} UTC`;

  async function loadKeys() {
    try {
      jobs.add(await api.sshAuth(), "Giving DDEV your SSH keys");
    } catch (err) {
      error = errorMessage(err);
    }
  }

  onMount(async () => {
    dialog.showModal();
    servers = await api.serversList(project.name).catch(() => []);
    try {
      envs = await api.siteEnvironments(project.name);
    } catch (e) {
      error = errorMessage(e);
    }
  });

  async function sync(env: string, what: "db" | "files" | "both", push: boolean) {
    error = null;
    try {
      const job = await api.environmentSync(project.name, env, what, push, push ? typed.trim() : null);
      jobs.add(job, `${push ? "Pushing" : "Pulling"} the ${whatLabel[what]} ${push ? "to" : "from"} ${env}`, { project: project.name });
      dialog.close();
    } catch (e) {
      error = errorMessage(e);
    }
  }
</script>

{#snippet buttons(e: Env, verb: "pull" | "push")}
  {#if has(e, "db", verb)}<button class="btn" disabled={busy} onclick={() => (verb === "pull" ? sync(e.name, "db", false) : (pushing = { env: e.name, what: "db" }))}>Database</button>{/if}
  {#if has(e, "files", verb)}<button class="btn" disabled={busy} onclick={() => (verb === "pull" ? sync(e.name, "files", false) : (pushing = { env: e.name, what: "files" }))}>Files</button>{/if}
  {#if has(e, "db", verb) && has(e, "files", verb)}<button class="btn" disabled={busy} onclick={() => (verb === "pull" ? sync(e.name, "both", false) : (pushing = { env: e.name, what: "both" }))}>Both</button>{/if}
{/snippet}

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="env-title">
  <h2 id="env-title">Environments <span class="muted">{project.name}</span></h2>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {#if !envs}
    {#if !error}<p class="muted">Loading…</p>{/if}
  {:else if !envs.length}
    <p>This site has no environments set up yet.</p>
    <p class="muted small">
      Portside uses DDEV's own hosting connections: a file per environment in the site's .ddev/providers folder (for example
      live.yaml or staging.yaml). Many hosts and DDEV's examples in that folder show how to write one. Once a file is there, it
      shows up here.
    </p>
  {:else if pushing}
    <p class="warn">
      Pushing replaces the {whatLabel[pushing.what]} on <strong>{pushing.env}</strong> with this site's. That can't be undone
      from here. Make sure {pushing.env} has a backup.
    </p>
    <label class="field">
      <span>Type <strong class="mono">{project.name}</strong> to confirm</span>
      <input class="mono" type="text" bind:value={typed} autocomplete="off" spellcheck="false" />
    </label>
    <div class="row end">
      <button class="btn" onclick={() => ((pushing = null), (typed = ""))}>Cancel</button>
      <button class="btn btn-danger" disabled={typed.trim() !== project.name || busy} onclick={() => pushing && sync(pushing.env, pushing.what, true)}>
        Push to {pushing.env}
      </button>
    </div>
  {:else}
    <p class="muted small">Pulling takes a snapshot of this site's database first, so you can undo it from Snapshots.</p>
    <ul class="list">
      {#each envs as e (e.name)}
        <li>
          <strong class="mono">{e.name}</strong>
          {#if e.can.some((c) => c.endsWith("-pull"))}
            <div class="row"><span class="muted small verb">Pull</span>{@render buttons(e, "pull")}</div>
          {/if}
          {#if e.can.some((c) => c.endsWith("-push"))}
            <div class="row"><span class="muted small verb">Push</span>{@render buttons(e, "push")}</div>
          {/if}
        </li>
      {/each}
    </ul>
    <p class="muted small">Connections use the SSH keys and tokens DDEV already has. If a pull can't sign in, the error says what's missing.</p>
  {/if}
  {#if !pushing}
    <h3>Servers (SSH)</h3>
    <p class="muted small">
      Upload this site's files to a server you reach over SSH (for example to launch it, or update it), or copy a server's
      files and database into this site. You always see what would change first. Nothing is ever deleted on either side.
    </p>
    {#if flight}
      <div class="plan">
        <strong>{flight.down ? `Copy from ${flight.server} into this site` : `Upload this site to ${flight.server}`}</strong>
        {#if flight.checking}
          <p class="muted">Checking what would change…</p>
        {:else if flight.plan}
          <p>
            {flight.plan.newFiles} new {flight.plan.newFiles === 1 ? "file" : "files"}, {flight.plan.changedFiles} changed, {flight.plan.newFolders} new
            {flight.plan.newFolders === 1 ? "folder" : "folders"}{flight.down ? " (files only)" : ""}.
          </p>
          {#if flight.plan.items.length}
            <ul class="items mono">
              {#each flight.plan.items as [kind, path], i (i)}<li><span class="kind">{kind}</span> {path}</li>{/each}
            </ul>
          {/if}
          {#if !flight.down && flight.plan.newerOnServer?.length}
            <div class="drift" role="alert">
              <strong>Changed on {flight.server} since your copy</strong>
              <p class="small">
                {flight.plan.newerOnServer.length}
                {flight.plan.newerOnServer.length === 1 ? "file was" : "files were"} changed on the server after the copy here. Uploading replaces them with this
                site's versions. Copy from the server first if you want to keep those changes.
              </p>
              <ul class="items mono">
                {#each flight.plan.newerOnServer.slice(0, 50) as f (f)}<li>{f}</li>{/each}
              </ul>
            </div>
          {/if}
          {#if flight.down}
            <label class="check"><input type="checkbox" bind:checked={pullFiles} /> Files</label>
            <label class="check"><input type="checkbox" bind:checked={pullDb} /> Database (a snapshot of this site's database is taken first)</label>
            <p class="muted small">Files here with the same names are replaced. Nothing here is deleted.</p>
          {:else}
            <p class="muted small">
              First, the server's folder is backed up on the server (in ~/portside-backups), so you can put it back from Backups. Nothing on the
              server is deleted. Databases aren't uploaded.
            </p>
          {/if}
          <div class="row end">
            <button class="btn" onclick={() => (flight = null)}>Cancel</button>
            <button class="btn btn-primary" disabled={busy || (flight.down && !pullFiles && !pullDb)} onclick={go}>
              {flight.down ? "Copy into this site" : "Back up the server, then upload"}
            </button>
          </div>
        {/if}
      </div>
    {:else if speed}
      <div class="plan">
        <strong>Speed: here and {speed.server}</strong>
        <label class="field"
          ><span>Pages to time (paths, separated by spaces, up to 5)</span><input
            class="mono"
            type="text"
            bind:value={speed.paths}
            spellcheck="false"
            autocomplete="off"
          /></label
        >
        {#if speed.report}
          <table class="parity">
            <thead><tr><th scope="col">Page</th><th scope="col">Here</th><th scope="col">{speed.server}</th><th scope="col"></th></tr></thead>
            <tbody>
              {#each speed.report.rows as r (r.path)}
                <tr class={{ differ: r.verdict !== "About the same" }}>
                  <th scope="row" class="mono">{r.path}</th>
                  <td>{ms(r.localMs)}</td>
                  <td>{ms(r.liveMs)}</td>
                  <td class="small">{r.verdict}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          <p class="small">{speed.report.summary}</p>
        {/if}
        <p class="muted small">Each page is loaded three times on both, and the middle time is shown. Only pages are read; nothing changes.</p>
        <div class="row end">
          <button class="btn" onclick={() => (speed = null)}>Back</button>
          <button class="btn btn-primary" disabled={speed.checking} onclick={runSpeed}>{speed.checking ? "Timing…" : "Time the pages"}</button>
        </div>
      </div>
    {:else if parity}
      <div class="plan">
        <strong>This site compared with {parity.server}</strong>
        {#if !parity.data}
          <p class="muted">Reading the server's versions…</p>
        {:else}
          <table class="parity">
            <thead><tr><th scope="col"></th><th scope="col">Here</th><th scope="col">{parity.server}</th><th scope="col"></th></tr></thead>
            <tbody>
              {#each parity.data.rows as r (r.what)}
                <tr class={{ differ: !r.same }}>
                  <th scope="row">{r.what}</th>
                  <td>{r.local}</td>
                  <td>{r.live}</td>
                  <td>
                    {#if r.fix}
                      <button class="btn" disabled={busy} onclick={() => match(r)}>Match {parity.server}</button>
                    {:else if r.same}
                      <span class="muted small">Same</span>
                    {/if}
                  </td>
                </tr>
                {#if r.note}<tr><td></td><td colspan="3" class="muted small">{r.note}</td></tr>{/if}
              {/each}
            </tbody>
          </table>
          {#if parity.data.missingLive.length}
            <p class="warn small">
              PHP extensions here but not on {parity.server}: <span class="mono">{parity.data.missingLive.join(", ")}</span>. Code that uses them
              works here and breaks there.
            </p>
          {/if}
          {#if parity.data.missingHere.length}
            <p class="muted small">
              On {parity.server} but not here: <span class="mono">{parity.data.missingHere.join(", ")}</span>. DDEV can add most of these (Site settings or
              an add-on).
            </p>
          {/if}
          <p class="muted small">Matching changes this site only, then restarts it. A database change takes a snapshot first.</p>
        {/if}
        <div class="row end"><button class="btn" onclick={() => (parity = null)}>Back</button></div>
      </div>
    {:else if backupsFor}
      <div class="plan">
        <strong>Backups on {backupsFor.server}</strong>
        {#if !backupsFor.list.length}
          <p class="muted">No backups yet. One is made before each upload.</p>
        {:else if restoring}
          <p class="warn">Put the files on {backupsFor.server} back as they were on {stampLabel(restoring)}? Files added since stay.</p>
          <label class="field"
            ><span>Type <strong class="mono">{project.name}</strong> to confirm</span><input class="mono" type="text" bind:value={restoreTyped} autocomplete="off" /></label
          >
          <div class="row end">
            <button class="btn" onclick={() => ((restoring = null), (restoreTyped = ""))}>Cancel</button>
            <button class="btn btn-danger" disabled={restoreTyped.trim() !== project.name || busy} onclick={rollback}>Restore</button>
          </div>
        {:else}
          <ul class="list">
            {#each backupsFor.list as b (b)}
              <li class="rowline"><span>{stampLabel(b)}</span><button class="btn" onclick={() => (restoring = b)}>Restore…</button></li>
            {/each}
          </ul>
        {/if}
        <div class="row end"><button class="btn" onclick={() => ((backupsFor = null), (restoring = null))}>Back</button></div>
      </div>
    {:else}
      <ul class="list">
        {#each servers as srv (srv.name)}
          <li>
            <strong class="mono">{srv.name}</strong>
            <span class="muted small mono">{srv.user}@{srv.host}:{srv.path}{srv.port !== 22 ? ` (port ${srv.port})` : ""}</span>
            <div class="row">
              <button class="btn" disabled={busy || !running} onclick={() => plan(srv.name, false)}>Upload…</button>
              <button class="btn" disabled={busy || !running} onclick={() => plan(srv.name, true)}>Copy from server…</button>
              <button class="btn btn-ghost" disabled={!running} onclick={() => compare(srv.name)}>Compare…</button>
              {#if srv.url}
                <button class="btn btn-ghost" disabled={!running} onclick={() => (speed = { server: srv.name, paths: "/", report: null, checking: false })}>Speed…</button>
              {/if}
              <button class="btn btn-ghost" onclick={() => editServer(srv)}>Edit</button>
              <button class="btn btn-ghost" onclick={() => showBackups(srv.name)}>Backups</button>
              <button class="btn btn-ghost" onclick={() => removeServer(srv.name)}>Forget</button>
            </div>
          </li>
        {/each}
      </ul>
      {#if !running && servers.length}<p class="muted small">Start the site to upload or copy.</p>{/if}
      {#if adding}
        <form onsubmit={saveServer} class="server-form">
          <label class="field"><span>Name</span><input type="text" bind:value={form.name} placeholder="live" autocomplete="off" readonly={editingServer} /></label>
          <label class="field"><span>Server address</span><input class="mono" type="text" bind:value={form.host} placeholder="example.com" autocomplete="off" spellcheck="false" /></label>
          <label class="field"><span>SSH user</span><input class="mono" type="text" bind:value={form.user} autocomplete="off" spellcheck="false" /></label>
          <label class="field"><span>Port</span><input type="number" bind:value={form.port} min="1" max="65535" /></label>
          <label class="field wide"><span>Folder on the server</span><input class="mono" type="text" bind:value={form.path} placeholder="/home/you/public_html" autocomplete="off" spellcheck="false" /></label>
          <label class="field wide"
            ><span>Live site's address (optional, for speed checks)</span><input
              class="mono"
              type="text"
              bind:value={form.url}
              placeholder="https://example.com"
              autocomplete="off"
              spellcheck="false"
            /></label
          >
          <div class="row end wide">
            <button type="button" class="btn" onclick={() => ((adding = false), (editingServer = false))}>Cancel</button>
            <button type="submit" class="btn btn-primary">Save server</button>
          </div>
        </form>
      {:else}
        <div class="row">
          <button class="btn" onclick={() => (adding = true)}>Add a server…</button>
          <button class="btn btn-ghost" disabled={busy} onclick={loadKeys} title="Runs ddev auth ssh, so DDEV can use your SSH keys">Use my SSH keys</button>
        </div>
      {/if}
    {/if}
  {/if}

  <div class="buttons">
    <button class="btn" onclick={() => dialog.close()}>Close</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
    overflow: auto;
    box-sizing: border-box;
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
  p {
    margin: 0 0 var(--ps-space-2);
  }
  .small {
    font-size: var(--ps-font-size-sm);
  }
  .list {
    list-style: none;
    margin: 0 0 var(--ps-space-2);
    padding: 0;
  }
  .list li {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-2);
    padding: var(--ps-space-2) 0;
    border-bottom: 1px solid var(--ps-border);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--ps-space-2);
  }
  .end {
    justify-content: flex-end;
  }
  .drift {
    margin: var(--ps-space-2) 0;
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-warning-bg);
  }
  .parity {
    width: 100%;
    border-collapse: collapse;
    margin: var(--ps-space-2) 0;
    font-size: var(--ps-font-size-sm);
  }
  .parity th,
  .parity td {
    text-align: left;
    padding: 6px 8px 6px 0;
    vertical-align: middle;
  }
  .parity thead th {
    color: var(--ps-text-muted);
    font-weight: 500;
  }
  .parity tr.differ td:nth-child(3) {
    font-weight: 600;
  }
  .parity tr.differ {
    background: var(--ps-warning-bg);
  }
  h3 {
    font-size: var(--ps-font-size-md, 1rem);
    margin: var(--ps-space-4) 0 var(--ps-space-2);
  }
  .plan {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-2);
    padding: var(--ps-space-3);
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
  }
  .items {
    list-style: none;
    margin: 0;
    padding: var(--ps-space-2);
    max-height: 180px;
    overflow: auto;
    background: var(--ps-surface-2);
    border-radius: var(--ps-radius-sm);
    font-size: var(--ps-font-size-sm);
  }
  .kind {
    display: inline-block;
    width: 5em;
    color: var(--ps-text-muted);
  }
  .check {
    display: flex;
    gap: var(--ps-space-2);
    align-items: center;
  }
  .rowline {
    flex-direction: row !important;
    justify-content: space-between;
    align-items: center;
  }
  .server-form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0 var(--ps-space-3);
  }
  .wide {
    grid-column: 1 / -1;
  }
  .verb {
    width: 3em;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-1);
    margin-bottom: var(--ps-space-3);
  }
  input {
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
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
