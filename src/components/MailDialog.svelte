<script lang="ts">
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorMessage, type MailMessage, type MailSummary, type Project } from "../lib/api";

  let { project, onClose }: { project: Project; onClose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let messages = $state<MailSummary[]>([]);
  let total = $state(0);
  let selected = $state<MailMessage | null>(null);
  let selectedId = $state<string | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(true);
  let confirmClear = $state(false);
  let view = $state<"html" | "text">("html");

  const webUrl = $derived(project.mailpit_https_url || project.mailpit_url);

  async function load() {
    try {
      const inbox = await api.mailList(project.name);
      messages = inbox.messages;
      total = inbox.total;
      error = null;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  async function show(id: string) {
    selectedId = id;
    try {
      selected = await api.mailMessage(project.name, id);
      view = selected.html ? "html" : "text";
      const m = messages.find((x) => x.id === id);
      if (m) m.read = true;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function clearAll() {
    try {
      await api.mailClear(project.name);
      selected = null;
      selectedId = null;
      confirmClear = false;
      await load();
    } catch (e) {
      error = errorMessage(e);
    }
  }

  function listKeys(e: KeyboardEvent) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const i = messages.findIndex((m) => m.id === selectedId);
    const next = messages[e.key === "ArrowDown" ? Math.min(i + 1, messages.length - 1) : Math.max(i - 1, 0)];
    if (next) {
      show(next.id);
      document.getElementById(`mail-${next.id}`)?.focus();
    }
  }

  function when(iso: string) {
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? iso : d.toLocaleString();
  }

  // Emails are shown in a sandboxed frame: no scripts, no forms, no
  // navigation, and the app's content policy blocks remote images.
  const htmlDoc = $derived(
    selected?.html ? `<!doctype html><meta charset="utf-8"><base target="_blank">${selected.html}` : "",
  );

  onMount(() => {
    dialog.showModal();
    load();
    // New mail shows up by itself while the inbox is open.
    const timer = setInterval(load, 5000);
    return () => clearInterval(timer);
  });
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="mail-title">
  <header>
    <h2 id="mail-title">Mail for {project.name}</h2>
    <div class="tools">
      <button class="btn" onclick={load}>Refresh</button>
      {#if confirmClear}
        <button class="btn btn-danger" onclick={clearAll}>Delete {total} emails</button>
        <button class="btn" onclick={() => (confirmClear = false)}>Keep</button>
      {:else}
        <button class="btn" onclick={() => (confirmClear = true)} disabled={!messages.length}>Delete all…</button>
      {/if}
      {#if webUrl}
        <button class="btn" onclick={() => openUrl(webUrl)} title="Open the full mail inbox in your default browser">
          Open in browser
        </button>
      {/if}
      <button class="btn" onclick={() => dialog.close()}>Close</button>
    </div>
  </header>
  <p class="muted note">Emails this site sends are caught here. None of them leave your computer.</p>

  {#if error}
    <p class="warn" role="alert">{error}</p>
  {/if}

  <div class="panes">
    <div class="list" role="listbox" aria-label="Emails" tabindex="-1" onkeydown={listKeys}>
      {#if loading}
        <p class="muted empty">Loading…</p>
      {:else if !messages.length}
        <p class="muted empty">No emails yet. When this site sends one, it appears here.</p>
      {/if}
      {#each messages as m (m.id)}
        <button
          id="mail-{m.id}"
          role="option"
          aria-selected={m.id === selectedId}
          class={{ unread: !m.read, active: m.id === selectedId }}
          onclick={() => show(m.id)}
        >
          <span class="subject">{m.subject || "(no subject)"}</span>
          <span class="meta muted">{m.from} · {when(m.created)}</span>
          <span class="snippet muted">{m.snippet}</span>
        </button>
      {/each}
    </div>
    <div class="message">
      {#if selected}
        <div class="head">
          <h3 class="selectable">{selected.subject || "(no subject)"}</h3>
          <p class="muted selectable">From {selected.from}<br />To {selected.to || "(nobody)"}<br />{when(selected.date)}</p>
          {#if selected.attachments.length}
            <p class="muted">Attachments: {selected.attachments.join(", ")}</p>
          {/if}
          {#if selected.html && selected.text}
            <div class="switch" role="group" aria-label="Show as">
              <button class="btn" aria-pressed={view === "html"} onclick={() => (view = "html")}>Formatted</button>
              <button class="btn" aria-pressed={view === "text"} onclick={() => (view = "text")}>Plain text</button>
            </div>
          {/if}
        </div>
        {#if view === "html" && selected.html}
          <iframe title="Email: {selected.subject}" sandbox="" srcdoc={htmlDoc}></iframe>
        {:else}
          <pre class="selectable">{selected.text}</pre>
        {/if}
      {:else if messages.length}
        <p class="muted empty">Pick an email to read it.</p>
      {/if}
    </div>
  </div>
</dialog>

<style>
  dialog {
    width: min(960px, calc(100vw - 48px));
    height: min(640px, calc(100vh - 48px));
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius);
    background: var(--ps-surface);
    color: var(--ps-text);
    padding: var(--ps-space-4);
    box-shadow: var(--ps-shadow);
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-2);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 35%);
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--ps-space-2);
    flex-wrap: wrap;
  }
  h2 {
    font-size: var(--ps-font-size-lg);
  }
  .tools {
    display: flex;
    gap: var(--ps-space-2);
    flex-wrap: wrap;
  }
  .note {
    margin: 0;
    font-size: var(--ps-font-size-sm);
  }
  .warn {
    margin: 0;
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-error-bg);
    color: var(--ps-error);
  }
  .panes {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(220px, 1fr) 2fr;
    gap: var(--ps-space-3);
  }
  .list {
    overflow: auto;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
  }
  .list button {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    text-align: left;
    padding: var(--ps-space-2) var(--ps-space-3);
    border: 0;
    border-bottom: 1px solid var(--ps-border);
    background: none;
    color: inherit;
    cursor: pointer;
  }
  .list button:hover,
  .list button:focus-visible {
    background: var(--ps-surface-2);
  }
  .list button.active {
    background: var(--ps-surface-2);
    box-shadow: inset 3px 0 0 var(--ps-accent);
  }
  .unread .subject {
    font-weight: 600;
  }
  .meta,
  .snippet {
    font-size: var(--ps-font-size-sm);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .message {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--ps-space-2);
    overflow: auto;
  }
  .head h3 {
    font-size: var(--ps-font-size-lg);
    margin-bottom: var(--ps-space-1);
  }
  .head p {
    margin: 0 0 var(--ps-space-2);
    font-size: var(--ps-font-size-sm);
  }
  .switch {
    display: flex;
    gap: var(--ps-space-1);
  }
  .switch [aria-pressed="true"] {
    border-color: var(--ps-accent);
  }
  iframe {
    flex: 1;
    min-height: 240px;
    width: 100%;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-email-bg);
  }
  pre {
    margin: 0;
    white-space: pre-wrap;
    word-break: break-word;
    font-size: var(--ps-font-size-sm);
  }
  .empty {
    padding: var(--ps-space-3);
    margin: 0;
  }
</style>
