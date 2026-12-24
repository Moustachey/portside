<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, errorMessage, type Settings, type SyncStatus } from "../lib/api";

  let { onChange }: { onChange: (s: Settings) => void } = $props();

  let status = $state<SyncStatus | null>(null);
  let folder = $state("");
  let passphrase = $state("");
  let repeat = $state("");
  let setting = $state(false);
  let busy = $state(false);
  let message = $state<{ kind: "ok" | "error"; text: string } | null>(null);

  async function load() {
    status = await api.syncStatus().catch(() => null);
  }
  onMount(load);

  const on = $derived(!!status?.folder);
  const when = (secs: number) => (secs ? new Date(secs * 1000).toLocaleString() : "not yet");

  async function chooseFolder() {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") folder = picked;
  }

  async function turnOn(e: SubmitEvent) {
    e.preventDefault();
    message = null;
    if (!folder) {
      message = { kind: "error", text: "Choose a folder your cloud storage keeps in step first." };
      return;
    }
    if (passphrase !== repeat) {
      message = { kind: "error", text: "The two passphrases don't match." };
      return;
    }
    busy = true;
    try {
      const r = await api.syncTurnOn(folder, passphrase);
      onChange(await api.getSettings());
      message = {
        kind: "ok",
        text: r.applied ? `Sync is on. Settings from ${r.fromDevice} are now on this computer too.` : "Sync is on.",
      };
      passphrase = repeat = "";
      setting = false;
      await load();
    } catch (err) {
      message = { kind: "error", text: errorMessage(err) };
    } finally {
      busy = false;
    }
  }

  async function syncNow() {
    busy = true;
    message = null;
    try {
      const r = await api.syncNow();
      if (r.applied) onChange(await api.getSettings());
      message = {
        kind: "ok",
        text: r.applied ? `Brought in changes from ${r.fromDevice}.` : r.written ? "This computer's changes are saved for your other computers." : "Everything is up to date.",
      };
    } catch (err) {
      message = { kind: "error", text: errorMessage(err) };
    } finally {
      busy = false;
      await load();
    }
  }

  async function turnOff() {
    busy = true;
    try {
      await api.syncTurnOff();
      onChange(await api.getSettings());
      message = { kind: "ok", text: "Sync is off on this computer. Your other computers keep syncing with each other." };
      await load();
    } catch (err) {
      message = { kind: "error", text: errorMessage(err) };
    } finally {
      busy = false;
    }
  }
</script>

<section class="card pad">
  <h2>Sync between your computers</h2>
  <p class="muted">
    Keep Portside's settings, site notes and server details the same on each of your computers, through a folder your cloud
    storage already syncs (such as Dropbox, Google Drive, iCloud Drive or OneDrive). It's encrypted with a passphrase only you
    know. Passwords, logins and licence keys never sync, and neither do your sites or folders.
  </p>

  {#if on && status}
    <p class="small">
      Syncing with <span class="mono">{status.folder}</span>. Last synced: {when(status.lastOk)}{status.lastFrom
        ? `, last changes from ${status.lastFrom}`
        : ""}.
    </p>
    {#if status.problem}
      <p class="error small" role="alert">{status.problem}</p>
    {/if}
    <p class="row">
      <button class="btn" onclick={syncNow} disabled={busy}>{busy ? "Syncing…" : "Sync now"}</button>
      {#if !status.hasPassphrase}
        <button class="btn" onclick={() => ((setting = true), (folder = status?.folder ?? ""))}>Enter passphrase…</button>
      {/if}
      <button class="btn btn-ghost" onclick={turnOff} disabled={busy}>Turn off</button>
    </p>
  {:else if !setting}
    <p class="row">
      <button class="btn" onclick={() => (setting = true)}>Set up sync…</button>
    </p>
  {/if}

  {#if setting}
    <form class="setup" onsubmit={turnOn}>
      <div class="field">
        <span>Folder</span>
        <p class="row">
          <span class="mono small">{folder || "No folder chosen"}</span>
          <button type="button" class="btn" onclick={chooseFolder}>Choose…</button>
        </p>
        <span class="hint muted small">Use the same folder on every computer. Portside keeps one file in it.</span>
      </div>
      <label class="field">
        <span>Passphrase</span>
        <input type="password" bind:value={passphrase} autocomplete="new-password" minlength="10" required />
        <span class="hint muted small">
          At least 10 characters. Already syncing on another computer? Use the same passphrase. Portside can't recover it, so
          keep it in your password manager.
        </span>
      </label>
      <label class="field">
        <span>Passphrase again</span>
        <input type="password" bind:value={repeat} autocomplete="new-password" required />
      </label>
      <p class="row">
        <button class="btn btn-primary" type="submit" disabled={busy}>{busy ? "Turning on…" : "Turn on sync"}</button>
        <button class="btn btn-ghost" type="button" onclick={() => (setting = false)}>Cancel</button>
      </p>
    </form>
  {/if}

  {#if message}
    <p class={{ small: true, ok: message.kind === "ok", error: message.kind === "error" }} role="status">{message.text}</p>
  {/if}
</section>

<style>
  .setup {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-3);
    margin-top: var(--ps-space-2);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-1);
  }
  .field input {
    max-width: 360px;
  }
  h2 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-3);
  }
  .ok {
    color: var(--ps-running);
  }
  .error {
    color: var(--ps-error);
  }
</style>
