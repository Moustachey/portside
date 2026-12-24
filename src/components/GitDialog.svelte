<script lang="ts">
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorMessage, type GitChange, type GitStatus, type Project } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let { project, onClose }: { project: Project; onClose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let status = $state<GitStatus | null>(null);
  let error = $state<string | null>(null);
  let note = $state<string | null>(null);
  let working = $state(false);
  let picked = $state<Record<string, boolean>>({});
  let message = $state("");
  let authorName = $state("");
  let authorEmail = $state("");
  let diffFor = $state<string | null>(null);
  let diff = $state("");
  let remote = $state("");
  let branches = $state<{ current: string; local: string[] }>({ current: "", local: [] });
  let newBranch = $state("");
  let secrets = $state<{ path: string; what: string }[] | null>(null);
  let ignores = $state<{ line: string; why: string }[]>([]);
  let ignorePicked = $state<Record<string, boolean>>({});

  async function loadIgnores() {
    ignores = await api.gitIgnoreSuggestions(project.name).catch(() => []);
    ignorePicked = Object.fromEntries(ignores.map((i) => [i.line, true]));
  }
  const ignoreChosen = $derived(ignores.filter((i) => ignorePicked[i.line]).map((i) => i.line));

  // A new selection needs a new check.
  $effect(() => {
    void chosen.join("\n");
    secrets = null;
  });

  async function loadBranches() {
    branches = await api.gitBranches(project.name).catch(() => ({ current: "", local: [] }));
  }

  function switchTo(branch: string, create: boolean) {
    step(async () => {
      await api.gitSwitch(project.name, branch, create);
      newBranch = "";
      await loadBranches();
      return create ? `Made and switched to ${branch}.` : `Switched to ${branch}.`;
    });
  }

  const busy = $derived(jobs.isBusy(project.name) || working);
  const chosen = $derived((status?.changes ?? []).filter((c) => picked[c.path]).map((c) => c.path));
  const all = $derived(!!status && chosen.length === status.changes.length);
  const kindLabel: Record<GitChange["kind"], string> = {
    added: "Added",
    changed: "Changed",
    removed: "Removed",
    renamed: "Renamed",
    new: "New",
    conflict: "Conflict",
  };

  async function refresh() {
    error = null;
    try {
      status = await api.gitStatus(project.name);
      if (status.repo) {
        loadBranches();
        loadIgnores();
      }
      picked = Object.fromEntries(status.changes.map((c) => [c.path, true]));
      if (diffFor && !status.changes.some((c) => c.path === diffFor)) diffFor = null;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function step(work: () => Promise<string | void>) {
    working = true;
    error = null;
    note = null;
    try {
      const out = await work();
      if (out) note = out;
      await refresh();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      working = false;
    }
  }

  async function showDiff(path: string) {
    if (diffFor === path) {
      diffFor = null;
      return;
    }
    diffFor = path;
    diff = "Loading…";
    try {
      diff = (await api.gitDiff(project.name, path)) || "No changes to show (for example a binary file).";
    } catch (e) {
      diff = errorMessage(e);
    }
  }

  async function commit(e: SubmitEvent) {
    e.preventDefault();
    // Look for secrets first; if any, ask before committing.
    if (secrets === null) {
      const found = await api.gitScan(project.name, all ? [] : chosen).catch(() => []);
      if (found.length) {
        secrets = found;
        return;
      }
    }
    secrets = null;
    step(async () => {
      // All files: let Git pick them up (also removals); otherwise only the ticked ones.
      await api.gitCommit(project.name, message, all ? [] : chosen, authorName, authorEmail);
      message = "";
      return "Committed.";
    });
  }

  const lineClass = (l: string) => (l.startsWith("+") && !l.startsWith("+++") ? "add" : l.startsWith("-") && !l.startsWith("---") ? "del" : l.startsWith("@@") ? "hunk" : "");

  onMount(() => {
    dialog.showModal();
    refresh();
  });
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="git-title">
  <h2 id="git-title">Git <span class="muted">{project.name}</span></h2>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {#if note}<p class="ok" role="status">{note}</p>{/if}

  {#if !status}
    {#if !error}<p class="muted">Loading…</p>{/if}
  {:else if !status.installed}
    <p>Git isn't installed on this computer. Install it, then open this again.</p>
    <p><button class="btn" onclick={() => openUrl("https://git-scm.com/downloads").catch(() => {})}>Get Git</button></p>
  {:else if !status.repo}
    <p>This site's folder isn't a Git repository yet.</p>
    <p class="muted small">Starting one adds a small .gitignore (system files and logs) if there's none. Nothing is committed until you choose.</p>
    <p><button class="btn btn-primary" disabled={busy} onclick={() => step(async () => api.gitInit(project.name))}>Start a repository</button></p>
  {:else}
    <div class="bar">
      {#if branches.local.length > 1}
        <select
          class="mono"
          aria-label="Branch"
          value={branches.current}
          disabled={busy}
          onchange={(e) => e.currentTarget.value !== branches.current && switchTo(e.currentTarget.value, false)}
        >
          {#each branches.local as b (b)}<option value={b}>{b}</option>{/each}
        </select>
      {:else}
        <span class="branch mono">{status.branch || "(no branch)"}</span>
      {/if}
      <form class="newbranch" onsubmit={(e) => (e.preventDefault(), newBranch.trim() && switchTo(newBranch.trim(), true))}>
        <input class="mono" type="text" bind:value={newBranch} placeholder="new-branch" aria-label="New branch name" autocomplete="off" spellcheck="false" />
        <button class="btn" type="submit" disabled={busy || !newBranch.trim()}>New branch</button>
      </form>
      {#if status.upstream}
        <span class="muted small">
          {status.upstream}{status.ahead ? ` · ${status.ahead} to push` : ""}{status.behind ? ` · ${status.behind} to pull` : ""}
        </span>
      {:else}
        <span class="muted small">Not linked to a remote</span>
      {/if}
      <span class="grow"></span>
      <button class="btn" disabled={busy} onclick={refresh}>Refresh</button>
      {#if status.upstream}
        <button class="btn" disabled={busy} onclick={() => step(() => api.gitSync(project.name, false))}>Pull</button>
        <button class="btn" disabled={busy || !status.ahead} onclick={() => step(() => api.gitSync(project.name, true))}>Push</button>
      {/if}
    </div>

    {#if !status.upstream}
      <form
        class="bar"
        onsubmit={(e) => {
          e.preventDefault();
          step(async () => {
            await api.gitLinkRemote(project.name, remote);
            remote = "";
            return "Linked and pushed.";
          });
        }}
      >
        <input
          class="mono grow"
          type="text"
          bind:value={remote}
          placeholder="https://github.com/you/site.git or git@host:you/site.git"
          aria-label="Remote repository address"
          spellcheck="false"
          autocomplete="off"
        />
        <button class="btn" type="submit" disabled={busy || !remote.trim()}>Link and push</button>
      </form>
    {/if}

    {#if status.changes.length === 0}
      <p class="muted">No changes since the last commit.</p>
    {:else}
      <div class="list">
        <label class="row head">
          <input
            type="checkbox"
            checked={all}
            onchange={(e) => (picked = Object.fromEntries(status!.changes.map((c) => [c.path, e.currentTarget.checked])))}
          />
          <span>{status.changes.length} changed {status.changes.length === 1 ? "file" : "files"}</span>
        </label>
        {#each status.changes as c (c.path)}
          <div class="row">
            <input type="checkbox" bind:checked={picked[c.path]} aria-label="Include {c.path}" />
            <span class="kind {c.kind}">{kindLabel[c.kind]}</span>
            <button class="path mono" onclick={() => showDiff(c.path)} aria-expanded={diffFor === c.path}>{c.path}</button>
          </div>
          {#if diffFor === c.path}
            <pre class="diff mono selectable">{#each diff.split("\n") as l, i (i)}<span class={lineClass(l)}>{l}
</span>{/each}</pre>
          {/if}
        {/each}
      </div>

      <form onsubmit={commit}>
        {#if !status.identity}
          <p class="muted small">Git needs a name and email for commits. They're used for this commit only.</p>
          <div class="pair">
            <input type="text" bind:value={authorName} placeholder="Your name" aria-label="Your name" autocomplete="name" />
            <input type="email" bind:value={authorEmail} placeholder="you@example.com" aria-label="Your email" autocomplete="email" />
          </div>
        {/if}
        {#if secrets}
          <div class="warn" role="alert">
            <p>These changes may include secrets. Anyone who can see this repository could read them:</p>
            <ul>
              {#each secrets as h (h.path + h.what)}<li><span class="mono">{h.path}</span>: {h.what}</li>{/each}
            </ul>
            <p>Untick those files, or commit anyway if you're sure.</p>
          </div>
        {/if}
        <textarea bind:value={message} rows="2" placeholder="What changed?" aria-label="Commit message"></textarea>
        <div class="bar end">
          <button
            class="btn btn-primary"
            type="submit"
            disabled={busy || !message.trim() || chosen.length === 0 || (!status.identity && (!authorName.trim() || !authorEmail.trim()))}
          >
            {secrets ? "Commit anyway" : `Commit ${all ? "all" : chosen.length}`}
          </button>
        </div>
      </form>
    {/if}
  {/if}

  {#if status?.repo && ignores.length}
    <details class="ignores">
      <summary>Files Git could leave out ({ignores.length} suggested for .gitignore)</summary>
      <p class="muted small">
        These are usually rebuilt, private or too big for Git. Ticked lines are added to the end of the site's .gitignore; the rest
        of the file stays as it is. Files Git already tracks stay tracked.
      </p>
      {#each ignores as i (i.line)}
        <label class="row">
          <input type="checkbox" bind:checked={ignorePicked[i.line]} />
          <span class="mono">{i.line}</span>
          <span class="muted small">{i.why}</span>
        </label>
      {/each}
      <div class="bar end">
        <button
          class="btn"
          disabled={busy || ignoreChosen.length === 0}
          onclick={() =>
            step(async () => {
              const n = await api.gitIgnoreAdd(project.name, ignoreChosen);
              await loadIgnores();
              return `Added ${n} ${n === 1 ? "line" : "lines"} to .gitignore.`;
            })}>Add to .gitignore</button
        >
      </div>
    </details>
  {/if}

  <div class="buttons">
    <button class="btn" onclick={() => dialog.close()}>Close</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(720px, calc(100vw - 48px));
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
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--ps-space-2);
    margin-bottom: var(--ps-space-3);
  }
  .end {
    justify-content: flex-end;
    margin: var(--ps-space-2) 0 0;
  }
  .grow {
    flex: 1;
  }
  .ignores {
    margin-top: var(--ps-space-3);
  }
  .ignores summary {
    cursor: pointer;
    margin-bottom: var(--ps-space-2);
  }
  .ignores .row {
    display: flex;
    align-items: center;
    gap: var(--ps-space-2);
    padding: 2px 0;
  }
  .newbranch {
    display: flex;
    gap: var(--ps-space-1);
  }
  .newbranch input,
  select {
    font: inherit;
    padding: 4px 8px;
    width: 9em;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .warn ul {
    margin: var(--ps-space-1) 0;
    padding-left: 1.2em;
  }
  .branch {
    font-weight: 600;
  }
  .list {
    max-height: 320px;
    overflow: auto;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    margin-bottom: var(--ps-space-3);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--ps-space-2);
    padding: 4px 10px;
    border-bottom: 1px solid var(--ps-border);
    min-width: 0;
  }
  .row.head {
    background: var(--ps-surface-2);
    font-size: var(--ps-font-size-sm);
  }
  .kind {
    flex: none;
    width: 6.5em;
    font-size: var(--ps-font-size-sm);
    color: var(--ps-text-muted);
  }
  .kind.conflict {
    color: var(--ps-error);
  }
  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
    font-size: var(--ps-font-size-sm);
    border: 0;
    background: none;
    color: var(--ps-text);
    cursor: pointer;
    padding: 2px 0;
  }
  .path:hover {
    text-decoration: underline;
  }
  .diff {
    margin: 0;
    max-height: 260px;
    overflow: auto;
    padding: var(--ps-space-2);
    background: var(--ps-surface-2);
    font-size: var(--ps-font-size-sm);
    white-space: pre;
  }
  .diff .add {
    color: var(--ps-running);
  }
  .diff .del {
    color: var(--ps-error);
  }
  .diff .hunk {
    color: var(--ps-text-muted);
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--ps-space-2);
    margin-bottom: var(--ps-space-2);
  }
  input[type="text"],
  input[type="email"],
  textarea {
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  textarea {
    width: 100%;
    box-sizing: border-box;
    resize: vertical;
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
  .ok {
    color: var(--ps-running);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    margin-top: var(--ps-space-4);
  }
</style>
