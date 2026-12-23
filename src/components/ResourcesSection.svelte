<script lang="ts">
  import { api, errorMessage, type Resources } from "../lib/api";

  // What Docker, each site and Portside are using. Read only: Portside
  // never deletes Docker images or volumes, which other projects may share.
  let data = $state<Resources | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);

  function size(bytes: number) {
    if (bytes <= 0) return "none";
    if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
    if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(0)} MB`;
    return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
  }

  const kinds: Record<string, string> = {
    Images: "Images (downloaded software)",
    Containers: "Containers",
    "Local Volumes": "Volumes (databases and other data)",
    "Build Cache": "Build cache",
  };

  async function load() {
    loading = true;
    error = null;
    try {
      data = await api.resources();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  const sites = $derived(
    [...(data?.sites ?? [])].sort((a, b) => b.memoryBytes - a.memoryBytes || a.name.localeCompare(b.name)),
  );
</script>

<section class="card pad" aria-labelledby="res-title">
  <div class="head">
    <h2 id="res-title">Resources</h2>
    <button class="btn" onclick={load} disabled={loading}>
      {loading ? "Measuring…" : data ? "Measure again" : "Measure"}
    </button>
  </div>
  {#if !data && !loading && !error}
    <p class="muted">See how much memory your sites use and how much disk Docker, snapshots and Portside take up.</p>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}

  {#if data}
    <h3>Sites</h3>
    {#if sites.length}
      <table>
        <thead><tr><th>Site</th><th>Memory</th><th>CPU</th><th>Snapshots</th></tr></thead>
        <tbody>
          {#each sites as s (s.name)}
            <tr>
              <td>{s.name}</td>
              <td>{s.running ? size(s.memoryBytes) : "stopped"}</td>
              <td>{s.running ? `${s.cpuPercent.toFixed(1)}%` : ""}</td>
              <td>{size(s.snapshotsBytes)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <p class="muted">No sites yet.</p>
    {/if}

    <h3>Docker disk use</h3>
    {#if data.docker.length}
      <table>
        <thead><tr><th>What</th><th>Count</th><th>Size</th><th>Unused</th></tr></thead>
        <tbody>
          {#each data.docker as d (d.kind)}
            <tr>
              <td>{kinds[d.kind] ?? d.kind}</td>
              <td>{d.count}{d.active ? ` (${d.active} in use)` : ""}</td>
              <td>{d.size}</td>
              <td>{d.reclaimable}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      <p class="muted small">
        This covers everything in Docker on this computer, not only your sites. Portside never deletes Docker data
        for you; use your Docker app to clean up if you want to.
      </p>
    {:else}
      <p class="muted">Docker isn't running, so its disk use can't be measured.</p>
    {/if}

    <h3>Portside</h3>
    <p>Settings, tools{data.appBytes > 1024 ** 3 ? " and the built-in engine" : ""}: {size(data.appBytes)}</p>
  {/if}
</section>

<style>
  .head {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  h3 {
    font-size: var(--ps-font-size);
    margin: var(--ps-space-4) 0 var(--ps-space-2);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--ps-font-size-sm);
  }
  th,
  td {
    text-align: left;
    padding: 4px var(--ps-space-2) 4px 0;
    border-bottom: 1px solid var(--ps-border);
  }
  th {
    color: var(--ps-text-muted);
    font-weight: 600;
  }
  p {
    margin: var(--ps-space-2) 0 0;
  }
  .small {
    font-size: var(--ps-font-size-sm);
  }
</style>
