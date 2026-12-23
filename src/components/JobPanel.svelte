<script lang="ts">
  import { jobs } from "../lib/jobs.svelte";
  import { fixer } from "../lib/fixes.svelte";
  import { api } from "../lib/api";
  import type { FixId } from "../lib/api";
  import CopyCommand from "./CopyCommand.svelte";
  import { ui } from "../lib/mode.svelte";

  const fixLabels: Record<FixId, string> = {
    "start-engine": "Start Docker",
    "use-other-ports": "Use other ports",
    "trust-https": "Trust HTTPS",
    "install-ddev": "Repair DDEV",
    "enable-wsl": "Turn on WSL",
    "join-docker-group": "Allow my account",
    "enable-docker-service": "Start Docker automatically",
    "install-docker-engine": "Install Docker Engine",
    "install-built-in-engine": "Set up the built-in engine",
    "use-running-context": "Use the running Docker engine",
    "install-hosts-helper": "Allow site addresses without a password",
    retry: "Try again",
    "open-health": "Open Health",
  };

  const starting = (fix: FixId) =>
    (fix === "start-engine" && fixer.engineStarting) || (fix === "install-ddev" && fixer.installing !== null) ||
    (fix === "install-built-in-engine" && fixer.engineInstalling !== null);
  // Jobs the person opened (Simple) or closed (Pro): Pro shows details first.
  let toggled = $state<number[]>([]);
  const isOpen = (id: number) => ui.pro !== toggled.includes(id);
  const toggle = (id: number) => (toggled = toggled.includes(id) ? toggled.filter((t) => t !== id) : [...toggled, id]);
  const visible = $derived(jobs.jobs.slice(0, 5));
</script>

{#if visible.length}
  <section class="jobs" aria-label="Recent activity">
    <h2 class="visually-hidden">Recent activity</h2>
    {#each visible as job (job.id)}
      <div class="job card">
        <div class="head">
        <button class="summary" onclick={() => toggle(job.id)} aria-expanded={isOpen(job.id)}>
          <span class="state {job.status}" aria-live="polite">
            {job.status === "running"
              ? "Working…"
              : job.status === "succeeded"
                ? "Done"
                : job.status === "cancelled"
                  ? "Cancelled"
                  : "Failed"}
          </span>
          <span class="name">{job.title}</span>
          <span class="muted">{isOpen(job.id) ? "Hide details" : "Show details"}</span>
        </button>
        {#if job.status === "running"}
          <button class="btn cancel" onclick={() => api.cancelJob(job.id)}>Cancel</button>
        {/if}
        </div>
        {#if job.status === "failed" && job.explanation}
          <div class="why" role="alert">
            <strong>{job.explanation.title}</strong>
            <p>{job.explanation.detail}</p>
            {#if job.explanation.fix}
              <button
                class="btn btn-primary"
                disabled={starting(job.explanation.fix)}
                onclick={() => job.explanation?.fix && fixer.run(job.explanation.fix, job)}
              >
                {starting(job.explanation.fix)
                  ? (job.explanation.fix === "install-ddev" ? fixer.installing : "Starting Docker…")
                  : fixLabels[job.explanation.fix]}
              </button>
            {/if}
          </div>
        {/if}
        {#if isOpen(job.id)}
          <div class="detail">
            <CopyCommand command={job.command} />
            <pre class="mono">{job.lines.map((l) => l.line).join("\n") || "No output yet."}</pre>
          </div>
        {/if}
      </div>
    {/each}
  </section>
{/if}

<style>
  .jobs {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-2);
  }
  .job {
    overflow: hidden;
  }
  .summary {
    width: 100%;
    display: flex;
    gap: var(--ps-space-3);
    align-items: center;
    padding: var(--ps-space-2) var(--ps-space-3);
    background: none;
    border: 0;
    cursor: pointer;
    text-align: left;
  }
  .name {
    flex: 1;
  }
  .state {
    font-size: var(--ps-font-size-sm);
    font-weight: 600;
  }
  .head {
    display: flex;
    align-items: center;
  }
  .head .summary {
    flex: 1;
  }
  .cancel {
    margin-right: var(--ps-space-3);
    padding: 2px 10px;
  }
  .state.cancelled {
    color: var(--ps-text-muted);
  }
  .state.succeeded {
    color: var(--ps-running);
  }
  .state.failed {
    color: var(--ps-error);
  }
  .why {
    padding: 0 var(--ps-space-3) var(--ps-space-3);
  }
  .why p {
    margin: var(--ps-space-1) 0 var(--ps-space-2);
  }
  .detail {
    padding: 0 var(--ps-space-3) var(--ps-space-3);
  }
  pre {
    margin: var(--ps-space-2) 0 0;
    max-height: 240px;
    overflow: auto;
    padding: var(--ps-space-2);
    background: var(--ps-surface-2);
    border-radius: var(--ps-radius-sm);
    white-space: pre-wrap;
  }
</style>
