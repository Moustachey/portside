<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type Project } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let {
    project,
    onClose,
    onError,
    onRemoved,
  }: { project: Project; onClose: () => void; onError: (msg: string) => void; onRemoved?: () => void } = $props();

  let dialog: HTMLDialogElement;
  let keepBackup = $state(true);
  // Off by default: files stay unless the person asks, and confirms.
  let deleteFiles = $state(false);
  let confirming = $state(false);
  let typed = $state("");
  let busy = $state(false);
  // In the dev sandbox, a site Portside didn't create is someone's real
  // site: it can only be taken off the list.
  let listOnly = $state(false);

  onMount(async () => {
    dialog.showModal();
    try {
      const [info, created] = await Promise.all([api.appInfo(), api.createdSites()]);
      listOnly = info.sandbox && !created.includes(project.name);
    } catch {
      listOnly = true;
    }
  });

  async function unlist() {
    busy = true;
    try {
      await api.unlistSite(project.name);
      dialog.close();
      onRemoved?.();
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (deleteFiles && !confirming) {
      confirming = true;
      return;
    }
    busy = true;
    try {
      const name = project.name;
      const started = await api.removeSite(name, keepBackup, deleteFiles);
      if (deleteFiles) {
        // Once DDEV has let the site go, its folder goes to the Trash.
        const stop = jobs.whenFinished((job) => {
          if (job.id !== started.jobId) return;
          stop();
          if (job.status === "succeeded") api.trashRemovedSite(name).catch((e) => onError(errorMessage(e)));
        });
      }
      jobs.add(started, deleteFiles ? `Removing ${name} and its files` : `Removing ${name}`, { project: name });
      dialog.close();
    } catch (e) {
      onError(errorMessage(e));
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="remove-title" aria-describedby="remove-desc">
  <h2 id="remove-title">Remove {project.name}?</h2>
  {#if listOnly}
  <div id="remove-desc">
    <p>Portside takes this site off its list. <strong>Nothing else changes</strong>: its files, settings and database stay exactly as they are.</p>
    <p class="muted">You added this site from your own folders, so the dev sandbox won't delete it.</p>
  </div>
  <div class="buttons">
    <button class="btn" onclick={() => dialog.close()}>Cancel</button>
    <button class="btn btn-primary" onclick={unlist} disabled={busy}>{busy ? "Removing…" : "Remove from list"}</button>
  </div>
  {:else}
  <div id="remove-desc">
    <p>Portside stops the site and removes it from DDEV, including its database.</p>
    <p>
      <strong>Your files stay where they are</strong> unless you choose below, in
      <span class="mono selectable">{project.shortroot || project.approot}</span>. You can add the folder again any time.
    </p>
  </div>
  <label class="check">
    <input type="checkbox" bind:checked={keepBackup} />
    <span>
      Keep a backup of the database first
      <span class="hint muted">Recommended. Saved in the site's .ddev/db_snapshots folder.</span>
    </span>
  </label>
  {#if !keepBackup && !deleteFiles}
    <p class="warn" role="alert">Without a backup, the database can't be brought back.</p>
  {/if}
  <label class="check">
    <input type="checkbox" bind:checked={deleteFiles} onchange={() => ((confirming = false), (typed = ""))} />
    <span>
      Also delete the site's files
      <span class="hint muted">Moves the whole site folder to the Trash, including any database backup kept in it.</span>
    </span>
  </label>
  {#if confirming}
    <div class="warn" role="alert">
      <p>
        The folder <span class="mono selectable">{project.shortroot || project.approot}</span> and everything in it will be moved to
        the Trash. You can put it back from the Trash until you empty it.
      </p>
      <label class="confirm">
        <span>Type <strong class="mono">{project.name}</strong> to confirm</span>
        <input class="mono" type="text" bind:value={typed} autocomplete="off" spellcheck="false" />
      </label>
    </div>
  {/if}
  <div class="buttons">
    <button class="btn" onclick={() => dialog.close()}>Cancel</button>
    <button class="btn btn-danger" onclick={remove} disabled={busy || (confirming && typed.trim() !== project.name)}>
      {busy ? "Removing…" : deleteFiles ? (confirming ? "Remove site and delete files" : "Continue…") : "Remove site"}
    </button>
  </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(480px, calc(100vw - 48px));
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
  .check {
    display: flex;
    gap: var(--ps-space-2);
    align-items: flex-start;
    margin: var(--ps-space-3) 0;
  }
  .check input {
    margin-top: 3px;
  }
  .hint {
    display: block;
    font-size: var(--ps-font-size-sm);
  }
  .warn {
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-error-bg);
    color: var(--ps-error);
  }
  .confirm {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-1);
  }
  .confirm input {
    font: inherit;
    padding: 6px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--ps-space-2);
    margin-top: var(--ps-space-4);
  }
</style>
