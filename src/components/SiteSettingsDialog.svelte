<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type Project } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let { project, onClose }: { project: Project; onClose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let phpVersions = $state<string[]>([]);
  let webservers = $state<string[]>([]);
  let php = $state("");
  let webserver = $state("");
  let original = $state({ php: "", webserver: "" });
  let error = $state<string | null>(null);
  let loading = $state(true);
  const busy = $derived(jobs.isBusy(project.name));
  const running = $derived(project.status.toLowerCase().startsWith("running"));
  const changed = $derived(php !== original.php || webserver !== original.webserver);

  const serverLabels: Record<string, string> = { "nginx-fpm": "nginx", "apache-fpm": "Apache" };

  onMount(async () => {
    dialog.showModal();
    try {
      const [choices, d] = await Promise.all([api.siteConfigChoices(), api.siteDetails(project.name)]);
      original = { php: d.phpVersion, webserver: d.webserver };
      php = d.phpVersion;
      webserver = d.webserver;
      // Keep the site's current values in the lists even if they're unusual.
      phpVersions = choices.phpVersions.includes(php) || !php ? choices.phpVersions : [...choices.phpVersions, php];
      webservers = choices.webservers.includes(webserver) || !webserver ? choices.webservers : [...choices.webservers, webserver];
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  });

  async function apply(e: SubmitEvent) {
    e.preventDefault();
    try {
      jobs.add(await api.setSiteConfig(project.name, php, webserver), `Changing ${project.name} to PHP ${php}`, {
        project: project.name,
      });
      dialog.close();
    } catch (err) {
      error = errorMessage(err);
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="cfg-title">
  <h2 id="cfg-title">PHP and web server <span class="muted">{project.name}</span></h2>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {#if loading}
    <p class="muted">Loading…</p>
  {:else}
    <form onsubmit={apply}>
      <label class="field">
        <span>PHP version</span>
        <select bind:value={php}>
          {#each phpVersions as v (v)}<option value={v}>PHP {v}{v === original.php ? " (now)" : ""}</option>{/each}
        </select>
      </label>
      <label class="field">
        <span>Web server</span>
        <select bind:value={webserver}>
          {#each webservers as w (w)}<option value={w}>{serverLabels[w] ?? w}{w === original.webserver ? " (now)" : ""}</option>{/each}
        </select>
      </label>
      <p class="muted">
        Saved in the site's .ddev/config.yaml{running ? ", then the site restarts" : ""}. Your files and database aren't
        touched.
      </p>
      <div class="buttons">
        <button type="button" class="btn" onclick={() => dialog.close()}>Cancel</button>
        <button type="submit" class="btn btn-primary" disabled={!changed || busy}>Apply</button>
      </div>
    </form>
  {/if}
</dialog>

<style>
  dialog {
    width: min(440px, calc(100vw - 48px));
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
