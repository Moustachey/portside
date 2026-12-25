<script lang="ts">
  import { onMount } from "svelte";
  import { open as pickFolder } from "@tauri-apps/plugin-dialog";
  import { api, errorMessage, type ImportSource, type Kit, type SiteLogin, type SiteTemplate, type StarterInfo } from "../lib/api";
  import { jobs } from "../lib/jobs.svelte";
  import { fixer } from "../lib/fixes.svelte";
  import Term from "./Term.svelte";

  let {
    onClose,
    onCreated,
    onPacksChanged,
  }: {
    onClose: () => void;
    onCreated: (name: string, login: SiteLogin | null) => void;
    onPacksChanged: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  let name = $state("");
  let kind = $state<SiteTemplate>("php");
  let starters = $state<StarterInfo[]>([]);
  let kits = $state<Kit[]>([]);
  let sources = $state<ImportSource[]>([]);
  let fromSite = $state("");
  let parent = $state("");
  let archive = $state("");
  let database = $state("");
  async function pickArchive() {
    const f = await pickFolder({ multiple: false, directory: false, filters: [{ name: "Site files", extensions: ["zip", "gz", "tgz", "tar"] }] });
    if (typeof f === "string") {
      archive = f;
      if (!name) name = slug(f.split(/[\\/]/).pop()?.replace(/\.(zip|tar\.gz|tgz|tar)$/i, "") ?? "");
    }
  }
  async function pickDatabase() {
    const f = await pickFolder({ multiple: false, directory: false, filters: [{ name: "Database", extensions: ["sql", "gz", "zip"] }] });
    if (typeof f === "string") database = f;
  }
  // Starter choices (from its Pack) and an optional login of the person's own.
  let chosen = $state<Record<string, string>>({});
  let ownLogin = $state(false);
  let adminUser = $state("admin");
  let adminEmail = $state("");
  let adminPassword = $state("");
  let domain = $state("ddev.site");
  const cleanDomain = $derived(domain.trim().toLowerCase().replace(/^\.+/, ""));
  const domainOk = $derived(/^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*$/.test(cleanDomain));
  let error = $state<string | null>(null);
  let busy = $state(false);

  type KindOption = { id: SiteTemplate; label: string; hint: string; starter?: StarterInfo };
  // Basic kinds are built in. Starters, Kits and other apps come from Packs
  // and the person's own Kits. Grouped so the list stays easy to scan.
  const fresh = $derived<KindOption[]>([
    ...starters.filter((st) => st.available).map((st) => ({ id: st.key, label: st.label, hint: st.description, starter: st })),
    { id: "php", label: "PHP", hint: "An empty PHP site with a starter page." },
    { id: "static", label: "Static HTML", hint: "Plain HTML, CSS and JavaScript files." },
    { id: "custom", label: "Custom setup", hint: "Pick the project type, PHP, database and web server yourself." },
  ]);
  const existing = $derived<KindOption[]>([
    { id: "backup", label: "From a backup", hint: "Your site's files (.zip, .tar.gz) and its database, if you have one." },
    ...sources.map((src) => ({ id: `from:${src.id}`, label: `From ${src.label}`, hint: src.hint })),
    ...kits.map((k) => ({ id: `kit:${k.id}`, label: `Kit: ${k.name}`, hint: k.description || `Saved from ${k.fromSite}.` })),
  ]);
  const more = $derived<KindOption[]>(
    starters.filter((st) => !st.available).map((st) => ({ id: st.key, label: st.label, hint: st.description, starter: st })),
  );
  const kinds = $derived<KindOption[]>([...fresh, ...existing, ...more]);

  // Custom setup: DDEV's own project types and settings.
  const customTypes: [string, string][] = [
    ["php", "PHP"],
    ["backdrop", "Backdrop"],
    ["cakephp", "CakePHP"],
    ["craftcms", "Craft CMS"],
    ["drupal11", "Drupal 11"],
    ["drupal10", "Drupal 10"],
    ["generic", "Generic (Node.js, Python or anything else)"],
    ["laravel", "Laravel"],
    ["magento2", "Magento 2"],
    ["shopware6", "Shopware 6"],
    ["silverstripe", "Silverstripe"],
    ["symfony", "Symfony"],
    ["typo3", "TYPO3"],
    ["wordpress", "WordPress"],
  ];
  let customSetup = $state({ type: "php", php: "8.3", database: "mariadb:10.11", webserver: "nginx-fpm", docroot: "" });
  const dbLabel = (v: string) => {
    const [t, ver] = v.split(":");
    return `${t === "mysql" ? "MySQL" : t === "mariadb" ? "MariaDB" : "PostgreSQL"} ${ver}`;
  };
  // Docker must answer before a site can be made.
  let needsEngine = $state(false);
  const source = $derived(kind.startsWith("from:") ? sources.find((src) => `from:${src.id}` === kind) : undefined);
  const sourceSite = $derived(source?.sites.find((x) => x.folder === fromSite));

  const selected = $derived(kinds.find((k) => k.id === kind));
  const starter = $derived(selected?.starter && selected.starter.available ? selected.starter : undefined);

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

  const locked = (k: KindOption) => !!k.starter && !k.starter.available;

  async function loadStarters() {
    try {
      starters = await api.listStarters();
    } catch {
      starters = [];
    }
  }

  onMount(() => {
    dialog.showModal();
    loadStarters();
    api.listKits().then((k) => (kits = k)).catch(() => {});
    api.importSources().then((x) => (sources = x)).catch(() => {});
    api.sitesFolder().then(async (p) => {
      parent ||= p;
      sitesRoot = p;
      subfolders = await api.listSubfolders(p).catch(() => []);
    });
    api.getSettings().then((s) => (domain = s.siteDomain || "ddev.site")).catch(() => {});
  });

  // Where the new site goes: the sites folder, one of its subfolders
  // (Personal, Work…) or any other folder.
  let sitesRoot = $state("");
  let subfolders = $state<string[]>([]);
  let place = $state("");
  let custom = $state("");
  async function choosePlace(value: string) {
    if (value === "other") {
      await changeFolder();
      if (parent && parent !== sitesRoot && !subfolders.some((f) => parent === `${sitesRoot}${sep}${f}`)) {
        custom = parent;
        place = "custom";
      } else {
        place = parent === sitesRoot ? "" : (parent.split(/[\\/]/).pop() ?? "");
      }
      return;
    }
    place = value;
    parent = value === "" ? sitesRoot : value === "custom" ? custom : `${sitesRoot}${sep}${value}`;
  }

  async function changeFolder() {
    const picked = await pickFolder({ directory: true, multiple: false, defaultPath: parent || undefined });
    if (typeof picked === "string") parent = picked;
  }

  async function switchOnPack(k: KindOption) {
    if (!k.starter) return;
    try {
      await api.setPackEnabled(k.starter.packId, true);
      onPacksChanged();
      await loadStarters();
      kind = k.id;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  // Scratch: deleted with its files after a week, unless kept.
  let scratch = $state(false);
  function markIfScratch(site: string) {
    if (scratch) api.markScratch(site, 7).catch(() => {});
  }

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!finalName) {
      error = "Give your site a name.";
      return;
    }
    busy = true;
    error = null;
    needsEngine = false;
    const engine = await api.engineStatus().catch(() => null);
    if (engine && !engine.running) {
      error = "Docker isn't running, and your sites run inside it. Start it, then create the site.";
      needsEngine = true;
      busy = false;
      return;
    }
    if (kind.startsWith("kit:")) {
      try {
        const siteDomain = cleanDomain === "ddev.site" ? null : cleanDomain;
        const made = await api.importBackup(finalName, "", null, siteDomain, parent || null, kind.slice(4));
        jobs.add(made.job, `Creating ${finalName} from a Kit`, { project: finalName });
        markIfScratch(finalName);
        onCreated(finalName, null);
        dialog.close();
      } catch (e) {
        error = errorMessage(e);
      } finally {
        busy = false;
      }
      return;
    }
    if (source) {
      try {
        if (!sourceSite) throw new Error(`Pick a site from ${source.label}.`);
        const siteDomain = cleanDomain === "ddev.site" ? null : cleanDomain;
        const made = await api.importFromSource(source.id, sourceSite.folder, finalName, siteDomain, parent || null);
        jobs.add(made.job, `Copying ${sourceSite.name} from ${source.label}`, { project: finalName });
        markIfScratch(finalName);
        onCreated(finalName, null);
        dialog.close();
      } catch (e) {
        error = errorMessage(e);
      } finally {
        busy = false;
      }
      return;
    }
    if (kind === "backup") {
      try {
        if (!archive) throw new Error("Pick the backup of the site's files.");
        const siteDomain = cleanDomain === "ddev.site" ? null : cleanDomain;
        const made = await api.importBackup(finalName, archive, database || null, siteDomain, parent || null);
        jobs.add(made.job, `Setting up ${finalName} from a backup`, { project: finalName });
        markIfScratch(finalName);
        onCreated(finalName, null);
        dialog.close();
      } catch (e) {
        error = errorMessage(e);
      } finally {
        busy = false;
      }
      return;
    }
    try {
      const siteDomain = cleanDomain === "ddev.site" ? null : cleanDomain;
      const options: Record<string, string> = kind === "custom" ? { ...customSetup } : {};
      for (const o of starter?.options ?? []) options[o.id] = chosen[o.id] ?? o.default;
      const admin = starter?.login && ownLogin ? { user: adminUser.trim(), email: adminEmail.trim(), password: adminPassword } : null;
      const created = await api.createSite(finalName, kind, parent || null, siteDomain, options, admin);
      const siteName = finalName;
      const siteKind = kind;
      const email = admin?.email || null;
      jobs.add(created.job, `Creating ${siteName}`, {
        project: siteName,
        retry: () => api.resumeSite(siteName, siteKind, created.folder, siteDomain, options, email),
      });
      markIfScratch(siteName);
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
    </label>

    <div class="field">
      <label for="site-domain">Address</label>
      <div class="address">
        <span class="mono">{finalName || "my-site"}.</span>
        <input
          id="site-domain"
          class="domain"
          bind:value={domain}
          autocomplete="off"
          spellcheck="false"
          aria-invalid={!domainOk}
          aria-describedby="domain-hint"
        />
      </div>
      <span id="domain-hint" class="hint muted">
        {#if !domainOk}
          Use lower case letters, numbers, dashes and dots, like local or test.
        {:else if cleanDomain === "ddev.site"}
          Works straight away. Change the ending (for example to local) if you prefer.
        {:else}
          Portside adds this address to your computer, which asks for your password once.
        {/if}
      </span>
    </div>

    <fieldset>
      <legend>Start a new site</legend>
      <div class="kinds">
        {#each fresh as k (k.id)}{@render kindOption(k)}{/each}
      </div>
    </fieldset>
    <fieldset>
      <legend>Bring an existing site</legend>
      <div class="kinds">
        {#each existing as k (k.id)}{@render kindOption(k)}{/each}
      </div>
    </fieldset>
    {#if more.length}
      <details class="more">
        <summary>More starters from Packs ({more.map((k) => k.label).join(", ")})</summary>
        <div class="kinds">
          {#each more as k (k.id)}{@render kindOption(k)}{/each}
        </div>
      </details>
    {/if}

    {#if kind === "custom"}
      <div class="custom">
        <label class="field">
          <span>Project type</span>
          <select bind:value={customSetup.type}>
            {#each customTypes as [v, l] (v)}<option value={v}>{l}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span>PHP version</span>
          <select bind:value={customSetup.php}>
            {#each ["8.4", "8.3", "8.2", "8.1", "8.5"] as v (v)}<option value={v}>{v}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span>Database</span>
          <select bind:value={customSetup.database}>
            {#each ["mariadb:10.11", "mariadb:11.4", "mariadb:11.8", "mysql:8.0", "mysql:8.4", "postgres:16", "postgres:17"] as v (v)}
              <option value={v}>{dbLabel(v)}</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span>Web server</span>
          <select bind:value={customSetup.webserver}>
            <option value="nginx-fpm">nginx</option>
            <option value="apache-fpm">Apache</option>
            <option value="generic">Generic (your own server, such as Node.js)</option>
          </select>
        </label>
        <label class="field wide">
          <span><Term word="docroot">Web folder</Term></span>
          <select bind:value={customSetup.docroot}>
            {#each ["", "public", "web", "docroot", "public_html", "pub", "html"] as v (v)}
              <option value={v}>{v === "" ? "The site folder itself" : v}</option>
            {/each}
          </select>
          <span class="hint muted">The folder your web server serves. You add your own code; DDEV sets everything else up.</span>
        </label>
      </div>
    {/if}

    <div class="field">
      <label for="site-place">Put it in</label>
      <div class="row">
        <select id="site-place" value={place} onchange={(e) => choosePlace(e.currentTarget.value)}>
          <option value="">{sitesRoot ? sitesRoot.split(/[\\/]/).filter(Boolean).pop() : "Sites"} (your sites folder)</option>
          {#each subfolders as f (f)}<option value={f}>{f}</option>{/each}
          {#if custom}<option value="custom">{custom}</option>{/if}
          <option value="other">Another folder…</option>
        </select>
      </div>
      <span class="hint muted mono selectable">{folder || "…"}</span>
    </div>

    {#if source}
      <label class="field">
        <span>Site in {source.label}</span>
        <select
          value={fromSite}
          onchange={(e) => {
            fromSite = e.currentTarget.value;
            const picked = source.sites.find((x) => x.folder === fromSite);
            if (picked && !name) name = slug(picked.name);
          }}
        >
          <option value="" disabled>Choose a site…</option>
          {#each source.sites as x (x.folder)}<option value={x.folder}>{x.name}</option>{/each}
        </select>
        {#if sourceSite}
          <span class="hint muted">
            {sourceSite.database
              ? `Database: ${sourceSite.database.split(/[\\/]/).pop()}`
              : "No saved database found, so the copy starts without one. Stop the site in its app first, then try again."}
          </span>
        {/if}
      </label>
    {/if}

    {#if kind === "backup"}
      <div class="field">
        <span>Site files</span>
        <div class="row">
          <span class="mono path selectable">{archive || "A .zip, .tar.gz or .tar file"}</span>
          <button type="button" class="btn" onclick={pickArchive}>Choose…</button>
        </div>
      </div>
      <div class="field">
        <span>Database <span class="muted">(optional)</span></span>
        <div class="row">
          <span class="mono path selectable">{database || "Found in the backup, if it has one .sql file at the top"}</span>
          <button type="button" class="btn" onclick={pickDatabase}>Choose…</button>
        </div>
      </div>
    {/if}

    {#if starter}
      {#each starter.options as o (o.id)}
        <label class="field">
          <span>{o.label}</span>
          <select value={chosen[o.id] ?? o.default} onchange={(e) => (chosen[o.id] = e.currentTarget.value)}>
            {#each o.choices as c (c)}<option value={c}>{c === "latest" ? "Latest" : c}</option>{/each}
          </select>
          {#if o.hint}<span class="hint muted">{o.hint}</span>{/if}
        </label>
      {/each}
      {#if starter.login}
        <label class="check">
          <input type="checkbox" bind:checked={ownLogin} />
          <span>Choose my own admin login <span class="hint muted">Otherwise Portside makes one and remembers it.</span></span>
        </label>
        {#if ownLogin}
          <div class="login">
            <label class="field"><span>User name</span><input bind:value={adminUser} autocomplete="off" spellcheck="false" /></label>
            <label class="field"><span>Email</span><input bind:value={adminEmail} placeholder="admin@example.test" autocomplete="off" spellcheck="false" /></label>
            <label class="field wide">
              <span>Password</span>
              <input bind:value={adminPassword} placeholder="Leave empty for a strong one" autocomplete="new-password" spellcheck="false" />
            </label>
          </div>
        {/if}
      {/if}
    {/if}

    <label class="check">
      <input type="checkbox" bind:checked={scratch} />
      <span
        >Scratch site <span class="hint muted"
          >For trying something out: deleted with its files after 7 days, unless you keep it.</span
        ></span
      >
    </label>

    {#if error}
      <p class="error" role="alert">
        {error}
        {#if needsEngine}
          <button type="button" class="btn" disabled={fixer.engineStarting} onclick={() => fixer.startEngine()}>
            {fixer.engineStarting ? "Starting Docker…" : "Start Docker"}
          </button>
        {/if}
      </p>
    {/if}

    <div class="buttons">
      <button type="button" class="btn" onclick={() => dialog.close()}>Cancel</button>
      <button type="submit" class="btn btn-primary" disabled={busy || !finalName || !domainOk || locked(kinds.find((k) => k.id === kind) ?? kinds[0])}>
        {busy ? "Creating…" : "Create site"}
      </button>
    </div>
  </form>
</dialog>

{#snippet kindOption(k: KindOption)}
  <label class={["kind", { selected: kind === k.id }]}>
    <input type="radio" name="kind" value={k.id} bind:group={kind} disabled={locked(k)} />
    <span>
      <strong>{k.label}</strong>
      <span class="hint muted">{k.hint}</span>
      {#if locked(k)}
        <span class="hint">
          Part of the {k.starter?.packName}.
          <button type="button" class="linkish" onclick={() => switchOnPack(k)}>Switch it on</button>
        </span>
      {/if}
    </span>
  </label>
{/snippet}

<style>
  dialog {
    width: min(640px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
    overflow: auto;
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
  .login {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0 var(--ps-space-3);
  }
  .login .wide {
    grid-column: 1 / -1;
  }
  .check {
    display: flex;
    gap: var(--ps-space-2);
    align-items: flex-start;
  }
  .check .hint {
    display: block;
  }
  select {
    font: inherit;
    padding: 7px 10px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .address {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .address .domain {
    flex: 1;
    min-width: 0;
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
  .kinds {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--ps-space-2);
  }
  .more summary {
    cursor: pointer;
    font-size: var(--ps-font-size-sm);
    color: var(--ps-text-muted);
    margin-bottom: var(--ps-space-2);
  }
  .custom {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0 var(--ps-space-3);
    padding: var(--ps-space-3);
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    margin-bottom: var(--ps-space-3);
  }
  .custom .wide {
    grid-column: 1 / -1;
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
