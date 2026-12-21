<script lang="ts">
  import { jobs } from "../lib/jobs.svelte";
  import CopyCommand from "./CopyCommand.svelte";

  let expanded = $state<number | null>(null);
  const visible = $derived(jobs.jobs.slice(0, 5));
</script>

{#if visible.length}
  <section class="jobs" aria-label="Recent activity">
    <h2 class="visually-hidden">Recent activity</h2>
    {#each visible as job (job.id)}
      <div class="job card">
        <button class="summary" onclick={() => (expanded = expanded === job.id ? null : job.id)} aria-expanded={expanded === job.id}>
          <span class="state {job.status}" aria-live="polite">
            {job.status === "running" ? "Working…" : job.status === "succeeded" ? "Done" : "Failed"}
          </span>
          <span class="name">{job.title}</span>
          <span class="muted">{expanded === job.id ? "Hide output" : "Show output"}</span>
        </button>
        {#if expanded === job.id}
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
  .state.succeeded {
    color: var(--ps-running);
  }
  .state.failed {
    color: var(--ps-error);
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
