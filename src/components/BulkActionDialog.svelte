<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type Project, type SiteAction } from "../lib/api";
  import { jobs, type Job } from "../lib/jobs.svelte";

  let { projects, onClose }: { projects: Project[]; onClose: () => void } = $props();

  type Choice = { key: string; kind: string; action: SiteAction };
  let dialog: HTMLDialogElement;
  let choices = $state<Choice[]>([]);
  let loaded = $state(false);
  let pick = $state("");
  let ticked = $state<Record<string, boolean>>({});
  let running = $state(false);
  let results = $state<Record<string, "waiting" | "running" | "done" | "failed">>({});
  let error = $state<string | null>(null);
  let stop = false;

  const kindOf = (p: Project) => (p.type ?? "").toLowerCase();
  const choice = $derived(choices.find((c) => c.key === pick));
  const sites = $derived(choice ? projects.filter((p) => kindOf(p) === choice.kind) : []);
  const chosen = $derived(sites.filter((p) => ticked[p.name]));

  onMount(() => {
    dialog.showModal();
    const kinds = [...new Set(projects.map(kindOf).filter(Boolean))];
    Promise.all(
      kinds.map((kind) =>
        api
          .siteTools(kind)
          .then((v) => v.actions.map((action) => ({ key: `${kind}/${action.id}`, kind, action })))
          .catch(() => [] as Choice[]),
      ),
    ).then((lists) => {
      choices = lists.flat();
      pick = choices[0]?.key ?? "";
      loaded = true;
    });
  });

  // Tick every matching site when the action changes.
  $effect(() => {
    ticked = Object.fromEntries(sites.map((p) => [p.name, true]));
    results = {};
  });

  /** Wait for a job to finish. */
  function finished(id: number) {
    return new Promise<Job>((resolve) => {
      const stopListening = jobs.whenFinished((job) => {
        if (job.id === id) {
          stopListening();
          resolve(job);
        }
      });
    });
  }

  async function runAll() {
    if (!choice) return;
    const { action } = choice;
    if (action.confirm && !confirm(`${action.confirm}\n\nSites: ${chosen.map((p) => p.name).join(", ")}`)) return;
    running = true;
    stop = false;
    error = null;
    results = Object.fromEntries(chosen.map((p) => [p.name, "waiting" as const]));
    // One site at a time, so the computer isn't swamped.
    for (const p of chosen) {
      if (stop) break;
      results[p.name] = "running";
      try {
        const started = await api.siteActionRun(p.name, action.id);
        const done = finished(started.jobId);
        jobs.add(started, `${action.label} on ${p.name}`, { project: p.name });
        const job = await done;
        results[p.name] = job.status === "succeeded" ? "done" : "failed";
      } catch (e) {
        results[p.name] = "failed";
        error = `${p.name}: ${errorMessage(e)}`;
      }
    }
    running = false;
  }

  const label: Record<string, string> = { waiting: "Waiting", running: "Running…", done: "Done", failed: "Didn't work" };
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="bulk-title">
  <h2 id="bulk-title">Run on several sites</h2>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {#if !loaded}
    <p class="muted">Loading…</p>
  {:else if !choices.length}
    <p class="muted">None of your sites has quick actions. Packs add them (switch Packs on in Settings).</p>
  {:else}
    <label class="field">
      <span>Action</span>
      <select bind:value={pick} disabled={running}>
        {#each choices as c (c.key)}<option value={c.key}>{c.action.label} ({c.kind})</option>{/each}
      </select>
      {#if choice?.action.hint}<span class="muted small">{choice.action.hint}</span>{/if}
    </label>
    <ul class="list">
      {#each sites as p (p.name)}
        <li>
          <label>
            <input type="checkbox" bind:checked={ticked[p.name]} disabled={running} />
            <span>{p.name}</span>
          </label>
          {#if results[p.name]}<span class="state {results[p.name]}">{label[results[p.name]]}</span>{/if}
        </li>
      {/each}
    </ul>
    <p class="muted small">One site at a time. Stopped sites are started first.</p>
  {/if}
  <div class="buttons">
    {#if running}
      <button class="btn" onclick={() => (stop = true)}>Stop after this site</button>
    {:else}
      <button class="btn" onclick={() => dialog.close()}>Close</button>
    {/if}
    <button class="btn btn-primary" disabled={running || !chosen.length} onclick={runAll}>
      Run on {chosen.length} {chosen.length === 1 ? "site" : "sites"}
    </button>
  </div>
</dialog>

<style>
  dialog {
    width: min(520px, calc(100vw - 48px));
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
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-1);
    margin-bottom: var(--ps-space-3);
  }
  select {
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .list {
    list-style: none;
    margin: 0 0 var(--ps-space-2);
    padding: 0;
    max-height: 300px;
    overflow: auto;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
  }
  .list li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 10px;
    border-bottom: 1px solid var(--ps-border);
  }
  .list label {
    display: flex;
    gap: var(--ps-space-2);
    align-items: center;
  }
  .state {
    font-size: var(--ps-font-size-sm);
    color: var(--ps-text-muted);
  }
  .state.done {
    color: var(--ps-running);
  }
  .state.failed {
    color: var(--ps-error);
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
    gap: var(--ps-space-2);
    margin-top: var(--ps-space-4);
  }
</style>
