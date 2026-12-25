<script lang="ts">
  import { onMount } from "svelte";
  import { api, errorMessage, type DockerContainer, type DockerOverview, type DockerVolume } from "../lib/api";
  import { copyText } from "../lib/clipboard";
  import Term from "../components/Term.svelte";

  let { sandbox = false }: { sandbox?: boolean } = $props();

  let data = $state<DockerOverview | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let note = $state<string | null>(null);
  let working = $state<string | null>(null);
  let confirmVolume = $state<string | null>(null);
  let typed = $state("");
  let showOther = $state(true);

  async function load() {
    loading = true;
    error = null;
    try {
      data = await api.dockerOverview();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  }
  onMount(load);

  // Group containers by site, then DDEV's shared parts, then everything else.
  const groups = $derived.by(() => {
    const out: { title: string; hint: string; items: DockerContainer[] }[] = [];
    if (!data) return out;
    const bySite = new Map<string, DockerContainer[]>();
    for (const c of data.containers.filter((c) => c.site)) {
      bySite.set(c.site!, [...(bySite.get(c.site!) ?? []), c]);
    }
    for (const [site, items] of [...bySite.entries()].sort(([a], [b]) => a.localeCompare(b))) {
      out.push({ title: site, hint: "A DDEV site: web server, database and helpers", items });
    }
    const shared = data.containers.filter((c) => c.ddev && !c.site);
    if (shared.length) out.push({ title: "DDEV's shared parts", hint: "Used by every site, such as the router that answers each site's address", items: shared });
    const other = data.containers.filter((c) => !c.ddev);
    if (other.length && showOther) out.push({ title: "Not from DDEV", hint: "Containers other apps or you started", items: other });
    return out;
  });

  async function act(c: DockerContainer, action: "start" | "stop" | "remove") {
    working = c.id + action;
    error = note = null;
    try {
      await api.dockerContainerAction(c.id, action);
      note = `${action === "remove" ? "Removed" : action === "stop" ? "Stopped" : "Started"} ${c.name}.`;
      await load();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      working = null;
    }
  }

  async function removeVolume(v: DockerVolume) {
    working = v.name;
    error = note = null;
    try {
      await api.dockerRemoveVolume(v.name);
      note = `Removed the volume ${v.name}.`;
      confirmVolume = null;
      typed = "";
      await load();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      working = null;
    }
  }

  const stateLabel = (s: string) => ({ running: "Running", exited: "Stopped", created: "Not started", paused: "Paused", restarting: "Restarting", dead: "Broken" })[s] ?? s;
  const leftover = (v: DockerVolume) => v.usedBy.length === 0;
</script>

<div class="view">
  <header class="top">
    <div>
      <h1>Docker</h1>
      <p class="muted">Everything running in Docker on this computer, and which site it belongs to.</p>
    </div>
    <button class="btn" onclick={load} disabled={loading}>{loading ? "Loading…" : "Refresh"}</button>
  </header>

  <details class="card pad explain">
    <summary>Containers and volumes: what's the difference?</summary>
    <p>
      A <strong>container</strong> is a running program, such as a site's web server or database. DDEV makes a few for each site
      when you start it, and removes them when you stop it. Containers hold nothing you'd miss: they're rebuilt from images
      each time.
    </p>
    <p>
      A <strong>volume</strong> is stored data that outlives containers. A site's database lives in a volume, so it's still there
      after the site stops. Your site's own files stay in its folder, not in a volume.
    </p>
    <p>
      Stopped sites have no containers but keep their volumes. A volume no container uses is either a stopped site's data, or a
      leftover from a site or app that's gone.
    </p>
  </details>

  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if note}<p class="ok" role="status">{note}</p>{/if}

  {#if data && !data.available}
    <div class="card pad">
      <p>Docker isn't answering, so there's nothing to show. Start Docker from the Health page, then refresh.</p>
    </div>
  {:else if data}
    <section>
      <div class="section-head">
        <h2><Term word="container">Containers</Term> <span class="muted">({data.containers.length})</span></h2>
        <label class="check small"><input type="checkbox" bind:checked={showOther} /> Show containers not from DDEV</label>
      </div>
      {#if groups.length === 0}
        <p class="muted">No containers. Start a site and its containers appear here.</p>
      {/if}
      {#each groups as g (g.title)}
        <div class="card group">
          <div class="group-head">
            <strong>{g.title}</strong>
            <span class="muted small">{g.hint}</span>
          </div>
          {#each g.items as c (c.id)}
            <div class="item">
              <span class={["dot", c.state === "running" ? "on" : "off"]} aria-hidden="true"></span>
              <div class="grow">
                <div class="mono">{c.name}</div>
                <div class="muted small">{stateLabel(c.state)} · {c.image}{c.volumes.length ? ` · uses ${c.volumes.join(", ")}` : ""}</div>
              </div>
              {#if !c.ddev}
                {#if c.state === "running"}
                  <button class="btn" title="docker stop {c.id}" disabled={sandbox || working !== null} onclick={() => act(c, "stop")}>Stop</button>
                {:else}
                  <button class="btn" title="docker start {c.id}" disabled={sandbox || working !== null} onclick={() => act(c, "start")}>Start</button>
                  <button class="btn btn-ghost danger" title="docker rm {c.id}" disabled={sandbox || working !== null} onclick={() => act(c, "remove")}>Remove</button>
                {/if}
              {/if}
            </div>
          {/each}
        </div>
      {/each}
      <p class="muted small">DDEV's own containers are started and stopped from the Sites page, so DDEV stays in step.</p>
    </section>

    <section>
      <h2><Term word="volume">Volumes</Term> <span class="muted">({data.volumes.length})</span></h2>
      {#if data.volumes.length === 0}
        <p class="muted">No volumes.</p>
      {:else}
        <div class="card group">
          {#each data.volumes as v (v.name)}
            <div class="item">
              <span class={["dot", v.usedBy.length ? "on" : "off"]} aria-hidden="true"></span>
              <div class="grow">
                <div class="mono">{v.name}</div>
                <div class="muted small">
                  {v.holds || (v.site ? `Belongs to ${v.site}` : v.ddev ? "Made by DDEV" : "Not from DDEV")}
                  · {v.usedBy.length ? `used by ${v.usedBy.join(", ")}` : "not in use"}
                </div>
              </div>
              {#if leftover(v)}
                <button class="btn btn-ghost danger" disabled={working !== null} onclick={() => ((confirmVolume = v.name), (typed = ""))}>Remove…</button>
              {/if}
            </div>
            {#if confirmVolume === v.name}
              <form
                class="confirm"
                onsubmit={(e) => {
                  e.preventDefault();
                  removeVolume(v);
                }}
              >
                <p>
                  Removing a volume deletes its data for good: there's no Trash for volumes. If it's a database, it's gone unless you
                  have a backup. Type <span class="mono">{v.name}</span> to remove it.
                </p>
                <div class="row">
                  <input class="mono grow" type="text" bind:value={typed} aria-label="Volume name" spellcheck="false" autocomplete="off" />
                  <button class="btn danger-solid" type="submit" disabled={typed !== v.name || working !== null}>Remove volume</button>
                  <button class="btn btn-ghost" type="button" onclick={() => (confirmVolume = null)}>Cancel</button>
                  <button class="btn btn-ghost" type="button" onclick={() => copyText(`docker volume rm ${v.name}`)}>Copy command</button>
                </div>
              </form>
            {/if}
          {/each}
        </div>
        <p class="muted small">
          Portside won't remove a volume that's in use, one that belongs to a site you still have, or DDEV's shared cache.
          {#if sandbox}In the dev sandbox, it only removes volumes of sites it made.{/if}
        </p>
      {/if}
    </section>
  {/if}
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-4);
    max-width: 900px;
  }
  .top {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--ps-space-3);
  }
  h1 {
    font-size: var(--ps-font-size-xl);
  }
  h2 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-2);
  }
  .section-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: var(--ps-space-3);
  }
  .explain summary {
    cursor: pointer;
    font-weight: 600;
  }
  .explain p {
    margin: var(--ps-space-2) 0 0;
  }
  .group {
    margin-bottom: var(--ps-space-3);
    overflow: hidden;
  }
  .group-head {
    display: flex;
    gap: var(--ps-space-2);
    align-items: baseline;
    padding: var(--ps-space-2) var(--ps-space-3);
    background: var(--ps-surface-2);
  }
  .item {
    display: flex;
    align-items: center;
    gap: var(--ps-space-3);
    padding: var(--ps-space-2) var(--ps-space-3);
    border-top: 1px solid var(--ps-border);
  }
  .grow {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
  }
  .dot.on {
    background: var(--ps-running);
  }
  .dot.off {
    border: 2px solid var(--ps-stopped);
    box-sizing: border-box;
  }
  .confirm {
    padding: var(--ps-space-3);
    border-top: 1px solid var(--ps-border);
    background: var(--ps-error-bg);
  }
  .confirm p {
    margin: 0 0 var(--ps-space-2);
  }
  .row {
    display: flex;
    gap: var(--ps-space-2);
    align-items: center;
    flex-wrap: wrap;
  }
  .danger {
    color: var(--ps-error);
  }
  .danger-solid {
    background: var(--ps-error);
    color: var(--ps-accent-contrast);
    border-color: var(--ps-error);
  }
  .error {
    color: var(--ps-error);
  }
  .ok {
    color: var(--ps-running);
  }
  .small {
    font-size: var(--ps-font-size-sm);
  }
</style>
