<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type CustomAction } from "../lib/api";

  let actions = $state<CustomAction[]>([]);
  let draft = $state<CustomAction>({ id: "", label: "", command: "", projectType: "" });
  let editing = $state<string | null>(null);
  let message = $state<{ kind: "ok" | "error"; text: string } | null>(null);

  // DDEV project types, for "only show on".
  const types: [string, string][] = [
    ["", "Every site"],
    ["backdrop", "Backdrop"],
    ["cakephp", "CakePHP"],
    ["craftcms", "Craft CMS"],
    ["drupal11", "Drupal 11"],
    ["drupal10", "Drupal 10"],
    ["generic", "Generic"],
    ["laravel", "Laravel"],
    ["magento2", "Magento 2"],
    ["php", "PHP"],
    ["shopware6", "Shopware 6"],
    ["silverstripe", "Silverstripe"],
    ["symfony", "Symfony"],
    ["typo3", "TYPO3"],
    ["wordpress", "WordPress"],
  ];
  const typeLabel = (t: string) => types.find(([v]) => v === t)?.[1] ?? t;

  onMount(async () => {
    actions = await api.customActions().catch(() => []);
  });

  async function persist(next: CustomAction[], ok: string) {
    message = null;
    try {
      await api.setCustomActions(next);
      actions = next;
      message = { kind: "ok", text: ok };
      return true;
    } catch (e) {
      message = { kind: "error", text: errorMessage(e) };
      return false;
    }
  }

  function edit(a: CustomAction | null) {
    editing = a ? a.id : "new";
    draft = a ? { ...a } : { id: "", label: "", command: "", projectType: "" };
    message = null;
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    const item = { ...draft, label: draft.label.trim(), command: draft.command.trim() };
    let next: CustomAction[];
    if (editing === "new") {
      item.id = `a${Date.now().toString(36)}`;
      next = [...actions, item];
    } else {
      next = actions.map((a) => (a.id === editing ? item : a));
    }
    if (await persist(next, `Saved "${item.label}". It's in Tools, Quick actions on each site.`)) editing = null;
  }

  async function remove(a: CustomAction) {
    if (!confirm(`Remove the action "${a.label}"?`)) return;
    await persist(
      actions.filter((x) => x.id !== a.id),
      `Removed "${a.label}".`,
    );
  }
</script>

<section class="card pad">
  <h2>Your own actions</h2>
  <p class="muted">
    Buttons for commands you run often, such as building front-end files or clearing a cache. Each runs inside the site's web
    container (with <span class="mono">ddev exec</span>) and appears in Tools, Quick actions on the sites it's for.
  </p>

  {#if actions.length}
    <ul class="list">
      {#each actions as a (a.id)}
        <li>
          <div class="grow">
            <strong>{a.label}</strong>
            <span class="muted small">{typeLabel(a.projectType)}</span>
            <div class="mono small">{a.command}</div>
          </div>
          <button class="btn" onclick={() => edit(a)}>Edit</button>
          <button class="btn btn-ghost" onclick={() => remove(a)}>Remove</button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if editing}
    <form class="form" onsubmit={save}>
      <label class="field"><span>Name</span><input type="text" bind:value={draft.label} maxlength="40" required placeholder="Build front-end" /></label>
      <label class="field"
        ><span>Command</span><input
          class="mono"
          type="text"
          bind:value={draft.command}
          maxlength="500"
          required
          spellcheck="false"
          autocomplete="off"
          placeholder="npm ci && npm run build"
        /></label
      >
      <label class="field"
        ><span>Show on</span>
        <select bind:value={draft.projectType}>
          {#each types as [v, l] (v)}<option value={v}>{l}</option>{/each}
        </select>
      </label>
      <p class="muted small">One line. Join steps with &&. It runs in the site's folder inside the container, with your site's tools.</p>
      <div class="row">
        <button class="btn btn-primary" type="submit">Save action</button>
        <button class="btn btn-ghost" type="button" onclick={() => (editing = null)}>Cancel</button>
      </div>
    </form>
  {:else}
    <p class="row"><button class="btn" onclick={() => edit(null)}>Add an action…</button></p>
  {/if}

  {#if message}
    <p class={{ small: true, ok: message.kind === "ok", error: message.kind === "error" }} role="status">{message.text}</p>
  {/if}
</section>

<style>
  h2 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-3);
  }
  .list {
    list-style: none;
    padding: 0;
    margin: 0 0 var(--ps-space-3);
  }
  .list li {
    display: flex;
    align-items: center;
    gap: var(--ps-space-2);
    padding: var(--ps-space-2) 0;
    border-bottom: 1px solid var(--ps-border);
  }
  .grow {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-3);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-1);
    max-width: 520px;
  }
  .row {
    display: flex;
    gap: var(--ps-space-2);
  }
  .ok {
    color: var(--ps-running);
  }
  .error {
    color: var(--ps-error);
  }
</style>
