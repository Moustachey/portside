<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type Project } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let { project, onClose }: { project: Project; onClose: () => void } = $props();

  type Env = { name: string; can: string[] };
  let dialog: HTMLDialogElement;
  let envs = $state<Env[] | null>(null);
  let error = $state<string | null>(null);
  let pushing = $state<{ env: string; what: "db" | "files" | "both" } | null>(null);
  let typed = $state("");

  const busy = $derived(jobs.isBusy(project.name));
  const has = (e: Env, part: string, verb: string) => e.can.includes(`${part}-${verb}`);
  const whatLabel = { db: "database", files: "files", both: "database and files" };

  onMount(async () => {
    dialog.showModal();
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
