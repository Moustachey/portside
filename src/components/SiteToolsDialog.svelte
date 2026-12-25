<script lang="ts">
  import { onMount } from "svelte";
  import { open as pickFiles } from "@tauri-apps/plugin-dialog";
  import {
    api,
    errorMessage,
    type CustomAction,
    type LibraryItem,
    type LicenceKey,
    type Project,
    type SiteAction,
    type SiteToolsView,
    type ToolAction,
    type ToolRow,
  } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let {
    project,
    view,
    canLogin = false,
    custom = [],
    onClose,
  }: { project: Project; view: SiteToolsView; canLogin?: boolean; custom?: CustomAction[]; onClose: () => void } = $props();
  const hasQuick = $derived(view.actions.length > 0 || custom.length > 0);

  async function runCustom(a: CustomAction) {
    error = null;
    try {
      jobs.add(await api.runCustomAction(project.name, a.id), `${a.label} on ${project.name}`, { project: project.name });
    } catch (e) {
      error = errorMessage(e);
    }
  }
  const tools = $derived(view.tools);
  const forms = $derived(view.forms);
  let library = $state<LibraryItem[]>([]);
  let licences = $state<LicenceKey[]>([]);
  let keyText = $state<Record<string, string>>({});

  let dialog: HTMLDialogElement;
  let tab = $state("");
  let rows = $state<ToolRow[] | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let addText = $state("");
  let filter = $state("");
  let values = $state<Record<string, string>>({});
  let preview = $state<string | null>(null);
  let previewing = $state(false);
  let waiting = 0;

  const running = $derived(project.status.toLowerCase().startsWith("running"));
  const busy = $derived(jobs.isBusy(project.name));
  const tool = $derived(tools.find((t) => t.id === tab));
  const form = $derived(forms.find((f) => f.id === tab));
  const text = (v: unknown) => (v === null || v === undefined ? "" : typeof v === "string" ? v : JSON.stringify(v));
  const shown = $derived(
    (rows ?? []).filter((r) => !filter || Object.values(r).some((v) => text(v).toLowerCase().includes(filter.toLowerCase()))),
  );

  function applies(a: ToolAction, row: ToolRow) {
    if (a.login && !canLogin) return false;
    if (!a.when) return true;
    const v = text(row[a.when.field]);
    if (a.when.equals !== undefined && a.when.equals !== null && v !== a.when.equals) return false;
    if (a.when.notEquals !== undefined && a.when.notEquals !== null && v === a.when.notEquals) return false;
    return true;
  }

  async function load() {
    if (!tool) return;
    error = null;
    rows = null;
    if (!running) return;
    loading = true;
    try {
      rows = await api.siteToolRows(project.name, tool.id);
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  function pick(id: string) {
    tab = id;
    filter = "";
    addText = "";
    preview = null;
    values = {};
    load();
  }

  async function watch(job: Promise<import("../lib/api").JobStarted>, label: string) {
    error = null;
    try {
      const started = await job;
      jobs.add(started, label, { project: project.name });
      // Refresh the list once the change has finished.
      waiting = started.jobId;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function quick(a: SiteAction) {
    if (a.confirm && !confirm(a.confirm)) return;
    error = null;
    try {
      jobs.add(await api.siteActionRun(project.name, a.id), `${a.label} on ${project.name}`, { project: project.name });
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function addToLibrary() {
    const picked = await pickFiles({ multiple: true, directory: false });
    const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
    if (!paths.length) return;
    error = null;
    try {
      library = await api.libraryAdd(paths);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function removeFromLibrary(file: string) {
    if (!confirm(`Remove ${file} from the Library? Sites it's installed in keep it.`)) return;
    try {
      library = await api.libraryRemove(file);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function install(file: string, how: string, label: string) {
    error = null;
    try {
      jobs.add(await api.libraryInstall(project.name, file, how), `${label}: ${file} on ${project.name}`, { project: project.name });
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function loadLicences() {
    try {
      licences = await api.licenceList((project.type ?? "").toLowerCase());
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function saveKey(id: string) {
    error = null;
    try {
      await api.licenceSave(id, keyText[id] ?? "");
      keyText[id] = "";
      await loadLicences();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function forgetKey(l: LicenceKey) {
    if (!confirm(`Remove the saved ${l.label} key from this computer? Sites that already have it keep it.`)) return;
    try {
      await api.licenceForget(l.id);
      await loadLicences();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function applyKey(l: LicenceKey) {
    error = null;
    try {
      jobs.add(await api.licenceApply(project.name, l.id), `Adding the ${l.label} licence to ${project.name}`, { project: project.name });
    } catch (e) {
      error = errorMessage(e);
    }
  }

  const fits = (file: string, exts: string[]) => exts.some((x) => file.toLowerCase().endsWith(x.toLowerCase()));
  const size = (b: number) => (b > 1048576 ? `${(b / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1024))} KB`);

  async function act(a: ToolAction, row: ToolRow) {
    if (!tool) return;
    const name = text(row[tool.key]);
    if (a.login) {
      try {
        await api.openSiteUrl(await api.adminLogin(project.name, name), project.name);
      } catch (e) {
        error = errorMessage(e);
      }
      return;
    }
    if (a.confirm && !confirm(`${a.confirm}\n\n${name}`)) return;
    await watch(api.siteToolRun(project.name, tool.id, a.id, row, null), `${a.label} ${name} on ${project.name}`);
  }

  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (!tool || !addText.trim()) return;
    await watch(api.siteToolRun(project.name, tool.id, "add", null, addText.trim()), `Adding ${addText.trim()} to ${project.name}`);
    addText = "";
  }

  const filled = $derived(!!form && form.inputs.every((i) => (values[i.id] ?? "").trim()));

  async function runPreview() {
    if (!form) return;
    previewing = true;
    error = null;
    try {
      preview = (await api.siteFormPreview(project.name, form.id, values)).trim() || "Nothing would change.";
    } catch (e) {
      error = errorMessage(e);
    } finally {
      previewing = false;
    }
  }

  async function applyForm() {
    if (!form) return;
    error = null;
    try {
      jobs.add(await api.siteFormApply(project.name, form.id, values), `${form.label} on ${project.name}`, {
        project: project.name,
      });
      dialog.close();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  onMount(() => {
    dialog.showModal();
    pick(view.actions.length || custom.length ? "quick" : (tools[0]?.id ?? forms[0]?.id ?? (view.installs.length ? "library" : "")));
    if (view.installs.length) api.libraryList().then((l) => (library = l)).catch(() => {});
    if (view.licences.length) loadLicences();
    // Refresh the list once a change from here has finished.
    return jobs.whenFinished((job) => {
      if (job.id === waiting) {
        waiting = 0;
        load();
      }
    });
  });
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="tools-title">
  <h2 id="tools-title">Tools <span class="muted">{project.name}</span></h2>
  <div class="tabs" role="tablist">
    {#if hasQuick}
      <button role="tab" aria-selected={tab === "quick"} class={{ on: tab === "quick" }} onclick={() => pick("quick")}>Quick actions</button>
    {/if}
    {#each tools as t (t.id)}
      <button role="tab" aria-selected={tab === t.id} class={{ on: tab === t.id }} onclick={() => pick(t.id)}>{t.label}</button>
    {/each}
    {#each forms as f (f.id)}
      <button role="tab" aria-selected={tab === f.id} class={{ on: tab === f.id }} onclick={() => pick(f.id)}>{f.label}</button>
    {/each}
    {#if view.licences.length}
      <button role="tab" aria-selected={tab === "licences"} class={{ on: tab === "licences" }} onclick={() => pick("licences")}>Licences</button>
    {/if}
    {#if view.installs.length}
      <button role="tab" aria-selected={tab === "library"} class={{ on: tab === "library" }} onclick={() => pick("library")}>Library</button>
    {/if}
  </div>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}

  {#if tab === "quick"}
    <ul class="quick">
      {#each view.actions as a (a.id)}
        <li>
          <div>
            <strong>{a.label}</strong>
            {#if a.hint}<span class="muted small">{a.hint}</span>{/if}
          </div>
          <button class="btn" disabled={busy} onclick={() => quick(a)}>Run</button>
        </li>
      {/each}
      {#each custom as a (a.id)}
        <li>
          <div>
            <strong>{a.label}</strong>
            <span class="muted small mono">ddev exec {a.command}</span>
          </div>
          <button class="btn" disabled={busy} onclick={() => runCustom(a)}>Run</button>
        </li>
      {/each}
    </ul>
    {#if custom.length}<p class="muted small">Your own actions come from Settings, Your own actions.</p>{/if}
  {:else if tab === "licences"}
    <p class="muted small">
      Save a licence key once (kept in your system's keychain where there is one), then add it to any site. Keys are never
      shown in commands or logs.
    </p>
    <ul class="quick">
      {#each licences as l (l.id)}
        <li>
          <div>
            <strong>{l.label}</strong>
            <span class="muted small">{l.saved ? "Key saved on this computer." : "No key saved yet."} {l.hint}</span>
            {#if !l.saved}
              <form class="bar" onsubmit={(e) => (e.preventDefault(), saveKey(l.id))}>
                <input
                  class="mono"
                  type="password"
                  value={keyText[l.id] ?? ""}
                  oninput={(e) => (keyText[l.id] = e.currentTarget.value)}
                  placeholder="Paste your licence key"
                  aria-label="{l.label} licence key"
                  autocomplete="off"
                  spellcheck="false"
                />
                <button class="btn" type="submit" disabled={!(keyText[l.id] ?? "").trim()}>Save</button>
              </form>
            {/if}
          </div>
          {#if l.saved}
            <button class="btn" disabled={busy || !running} onclick={() => applyKey(l)} title={running ? "" : "Start the site first"}>Add to this site</button>
            <button class="btn btn-ghost" onclick={() => forgetKey(l)}>Remove</button>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if tab === "library"}
    <p class="muted small">Files you keep to install into sites, such as downloaded extensions. They stay on this computer.</p>
    <div class="table-wrap">
      <table>
        <tbody>
          {#each library as item (item.name)}
            <tr>
              <td class="selectable mono">{item.name} <span class="muted">{size(item.bytes)}</span></td>
              <td class="acts">
                {#each view.installs.filter((d) => fits(item.name, d.extensions)) as d (d.id)}
                  <button class="btn small-btn" disabled={busy} onclick={() => install(item.name, d.id, d.label)}>{d.label}</button>
                {/each}
                <button class="btn small-btn" onclick={() => removeFromLibrary(item.name)}>Remove</button>
              </td>
            </tr>
          {:else}
            <tr><td class="muted">The Library is empty.</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
    <div class="bar end"><button class="btn" onclick={addToLibrary}>Add files…</button></div>
  {:else if tool}
    {#if tool.hint}<p class="muted small">{tool.hint}</p>{/if}
    {#if !running}
      <p class="muted">Start the site to see this.</p>
    {:else if loading}
      <p class="muted">Loading…</p>
    {:else if rows}
      <div class="bar">
        <input type="search" placeholder="Filter" bind:value={filter} aria-label="Filter {tool.label}" />
        <button class="btn" onclick={load} disabled={busy}>Refresh</button>
      </div>
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              {#each tool.columns as c (c.field)}<th>{c.label}</th>{/each}
              <th><span class="sr-only">Actions</span></th>
            </tr>
          </thead>
          <tbody>
            {#each shown as row, i (text(row[tool.key]) + i)}
              <tr>
                {#each tool.columns as c (c.field)}<td class="selectable">{text(row[c.field])}</td>{/each}
                <td class="acts">
                  {#each tool.actions.filter((a) => applies(a, row)) as a (a.id)}
                    <button class="btn small-btn" disabled={busy} onclick={() => act(a, row)}>{a.label}</button>
                  {/each}
                </td>
              </tr>
            {:else}
              <tr><td colspan={tool.columns.length + 1} class="muted">Nothing here.</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if tool.add}
        <form class="bar" onsubmit={add}>
          <input class="mono" type="text" bind:value={addText} placeholder={tool.add.placeholder} aria-label={tool.add.label} spellcheck="false" autocomplete="off" />
          <button class="btn" type="submit" disabled={!addText.trim() || busy}>{tool.add.label}</button>
        </form>
      {/if}
    {/if}
  {:else if form}
    {#if form.hint}<p class="muted small">{form.hint}</p>{/if}
    {#each form.inputs as inp (inp.id)}
      <label class="field">
        <span>{inp.label}</span>
        <input
          class="mono"
          type="text"
          value={values[inp.id] ?? ""}
          oninput={(e) => ((values[inp.id] = e.currentTarget.value), (preview = null))}
          placeholder={inp.placeholder}
          spellcheck="false"
          autocomplete="off"
        />
      </label>
    {/each}
    {#if preview !== null}<pre class="mono selectable out">{preview}</pre>{/if}
    <p class="muted small">
      {running ? "" : "Start the site first. "}{form.snapshotFirst ? "A database snapshot is taken first, so you can undo this from Snapshots." : ""}
    </p>
    <div class="bar end">
      {#if form.preview.length}
        <button class="btn" disabled={!filled || previewing || !running} onclick={runPreview}>{previewing ? "Checking…" : "Preview"}</button>
      {/if}
      <button class="btn btn-primary" disabled={!filled || busy || !running || (form.preview.length > 0 && preview === null)} onclick={applyForm}>Apply</button>
    </div>
  {/if}

  <div class="buttons">
    <button class="btn" onclick={() => dialog.close()}>Close</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(760px, calc(100vw - 48px));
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
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: var(--ps-space-1);
    margin-bottom: var(--ps-space-3);
    border-bottom: 1px solid var(--ps-border);
  }
  .tabs button {
    font: inherit;
    padding: 6px 12px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--ps-text-muted);
    cursor: pointer;
  }
  .tabs button.on {
    color: var(--ps-text);
    border-bottom-color: var(--ps-accent);
  }
  .bar {
    display: flex;
    gap: var(--ps-space-2);
    margin: var(--ps-space-2) 0;
  }
  .bar input {
    flex: 1;
  }
  .end {
    justify-content: flex-end;
  }
  input {
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-1);
    margin-bottom: var(--ps-space-3);
  }
  .table-wrap {
    max-height: 340px;
    overflow: auto;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--ps-font-size-sm);
  }
  th,
  td {
    text-align: left;
    padding: 6px 10px;
    border-bottom: 1px solid var(--ps-border);
    vertical-align: middle;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--ps-surface-2);
  }
  .quick {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .quick li {
    display: flex;
    align-items: center;
    gap: var(--ps-space-3);
    padding: var(--ps-space-2) 0;
    border-bottom: 1px solid var(--ps-border);
  }
  .quick li div {
    flex: 1;
    display: flex;
    flex-direction: column;
  }
  .acts {
    text-align: right;
    white-space: nowrap;
  }
  .small-btn {
    padding: 2px 8px;
    font-size: var(--ps-font-size-sm);
  }
  .out {
    max-height: 220px;
    overflow: auto;
    padding: var(--ps-space-2);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface-2);
    font-size: var(--ps-font-size-sm);
    white-space: pre-wrap;
  }
  .small {
    font-size: var(--ps-font-size-sm);
  }
  p {
    margin: 0 0 var(--ps-space-2);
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
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
</style>
