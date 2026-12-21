<script lang="ts">
  import { onMount } from "svelte";
  import { open as pickFolder } from "@tauri-apps/plugin-dialog";
  import { api, errorMessage, type SiteKind, type SiteLogin } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";

  let {
    wordpressOn,
    onClose,
    onCreated,
    onPacksChanged,
  }: {
    wordpressOn: boolean;
    onClose: () => void;
    onCreated: (name: string, login: SiteLogin | null) => void;
    onPacksChanged: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let name = $state("");
  let kind = $state<SiteKind>("php");
  let parent = $state("");
  let error = $state<string | null>(null);
  let busy = $state(false);

  const kinds: { id: SiteKind; label: string; hint: string }[] = [
    { id: "wordpress", label: "WordPress", hint: "Downloaded and installed for you, ready to log in." },
    { id: "php", label: "PHP", hint: "An empty PHP site with a starter page." },
    { id: "static", label: "Static HTML", hint: "Plain HTML, CSS and JavaScript files." },
  ];

  /** Turn whatever is typed into a valid web-address name. */
  function slug(text: string) {
    return text
      .toLowerCase()
      .normalize("NFKD")
      .replace(/[\u0300-\u036f]/g, "")
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+/, "")
      .slice(0, 63);
  }
  const finalName = $derived(slug(name).replace(/-+$/, ""));
  const sep = $derived(parent.includes("\\") ? "\\" : "/");
  const folder = $derived(parent && finalName ? `${parent.replace(/[\\/]+$/, "")}${sep}${finalName}` : parent);

  const locked = (id: SiteKind) => id === "wordpress" && !wordpressOn;

  onMount(() => {
    if (wordpressOn) kind = "wordpress";
    dialog.showModal();
    api.sitesFolder().then((p) => (parent ||= p));
  });

  async function changeFolder() {
    const picked = await pickFolder({ directory: true, multiple: false, defaultPath: parent || undefined });
    if (typeof picked === "string") parent = picked;
  }

  async function switchOnWordPress() {
    try {
      await api.setPackEnabled("wordpress", true);
      onPacksChanged();
      kind = "wordpress";
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!finalName) {
      error = "Give your site a name.";
      return;
    }
    busy = true;
    error = null;
    try {
      const created = await api.createSite(finalName, kind, parent || null);
      const siteName = finalName;
      const siteKind = kind;
      jobs.add(created.job, `Creating ${siteName}`, {
        project: siteName,
        retry: () => api.resumeSite(siteName, siteKind, created.folder),
      });
      onCreated(siteName, created.login);
      dialog.close();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="new-site-title">
  <form onsubmit={create}>
    <h2 id="new-site-title">New site</h2>

    <label class="field">
      <span>Name</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={name} placeholder="my-site" autocomplete="off" spellcheck="false" autofocus />
      {#if finalName}
        <span class="hint muted">Address: <span class="mono">{finalName}.ddev.site</span></span>
      {/if}
    </label>

    <fieldset>
      <legend>Type</legend>
      {#each kinds as k (k.id)}
        {@render kindOption(k)}
      {/each}
    </fieldset>

    <div class="field">
      <span>Folder</span>
      <div class="row">
        <span class="mono path selectable">{folder || "…"}</span>
        <button type="button" class="btn" onclick={changeFolder}>Change…</button>
      </div>
    </div>

    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="buttons">
      <button type="button" class="btn" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="btn btn-primary" disabled={busy || !finalName || (kind === "wordpress" && !wordpressOn)}>
        {busy ? "Creating…" : "Create site"}
      </button>
    </div>
  </form>
</dialog>

{#snippet kindOption(k: { id: SiteKind; label: string; hint: string })}
  <label class={["kind", { selected: kind === k.id }]}>
    <input type="radio" name="kind" value={k.id} bind:group={kind} disabled={locked(k.id)} />
    <span>
      <strong>{k.label}</strong>
      <span class="hint muted">{k.hint}</span>
      {#if locked(k.id)}
        <span class="hint">
          Needs the WordPress Pack.
          <button type="button" class="linkish" onclick={switchOnWordPress}>Switch it on</button>
        </span>
      {/if}
    </span>
  </label>
{/snippet}

<style>
  dialog {
    width: min(520px, calc(100vw - 48px));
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
  form {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-4);
  }
  h2 {
    font-size: var(--ps-font-size-lg);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-1);
  }
  input:not([type]) {
    font: inherit;
    padding: 7px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  fieldset {
    border: 0;
    padding: 0;
    margin: 0;
    display: grid;
    gap: var(--ps-space-2);
  }
  legend {
    margin-bottom: var(--ps-space-1);
  }
  .kind {
    display: flex;
    gap: var(--ps-space-2);
    align-items: flex-start;
    padding: var(--ps-space-2) var(--ps-space-3);
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    cursor: pointer;
  }
  .kind.selected {
    border-color: var(--ps-accent);
    background: var(--ps-accent-soft);
  }
  .kind input {
    margin-top: 3px;
  }
  .hint {
    display: block;
    font-size: var(--ps-font-size-sm);
  }
  .row {
    display: flex;
    gap: var(--ps-space-2);
    align-items: center;
  }
  .path {
    flex: 1;
    font-size: var(--ps-font-size-sm);
    overflow-wrap: anywhere;
  }
  .linkish {
    background: none;
    border: 0;
    padding: 0;
    color: var(--ps-accent);
    text-decoration: underline;
    cursor: pointer;
    font: inherit;
  }
  .error {
    color: var(--ps-error);
    margin: 0;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--ps-space-2);
  }
</style>
