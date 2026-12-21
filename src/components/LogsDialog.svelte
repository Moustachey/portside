<script lang="ts">
  import { onMount, tick } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { api, errorMessage, type LogService } from "../lib/api";
  import { copyText } from "../lib/clipboard";

  let { name, onClose }: { name: string; onClose: () => void } = $props();

  const MAX_LINES = 5000;
  let dialog: HTMLDialogElement;
  let box = $state<HTMLPreElement>();
  let service = $state<LogService>("web");
  let lines = $state<string[]>([]);
  let filter = $state("");
  let follow = $state(true);
  let ended = $state<string | null>(null);
  let copied = $state(false);
  let streamId: number | null = null;
  const unlisten: UnlistenFn[] = [];

  const shown = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    return q ? lines.filter((l) => l.toLowerCase().includes(q)) : lines;
  });

  async function start() {
    stop();
    lines = [];
    ended = null;
    try {
      streamId = await api.startLogs(name, service);
    } catch (e) {
      ended = errorMessage(e);
    }
  }

  function stop() {
    if (streamId !== null) api.stopLogs(streamId).catch(() => {});
    streamId = null;
  }

  async function scrollDown() {
    if (!follow) return;
    await tick();
    box?.scrollTo({ top: box.scrollHeight });
  }

  async function copyAll() {
    copied = await copyText(shown.join("\n"));
    setTimeout(() => (copied = false), 1500);
  }

  onMount(() => {
    dialog.showModal();
    (async () => {
      unlisten.push(
        await listen<{ streamId: number; line: string }>("logs://line", (e) => {
          if (e.payload.streamId !== streamId) return;
          lines.push(e.payload.line);
          if (lines.length > MAX_LINES) lines.splice(0, lines.length - MAX_LINES);
          scrollDown();
        }),
        await listen<{ streamId: number; message: string | null }>("logs://ended", (e) => {
          if (e.payload.streamId === streamId && e.payload.message) ended = e.payload.message;
        }),
      );
      await start();
    })();
    return () => {
      stop();
      unlisten.forEach((u) => u());
    };
  });
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="logs-title">
  <header>
    <h2 id="logs-title">Logs: {name}</h2>
    <div class="tools">
      <label class="visually-hidden" for="log-service">Service</label>
      <select id="log-service" bind:value={service} onchange={start}>
        <option value="web">Web server and PHP</option>
        <option value="db">Database</option>
      </select>
      <label class="visually-hidden" for="log-filter">Search logs</label>
      <input id="log-filter" type="search" placeholder="Search" bind:value={filter} />
      <label class="check"><input type="checkbox" bind:checked={follow} onchange={scrollDown} /> Follow</label>
      <button class="btn" onclick={copyAll} disabled={!shown.length}>{copied ? "Copied" : "Copy"}</button>
      <button class="btn" onclick={() => dialog.close()}>Close</button>
    </div>
  </header>

  {#if ended}<p class="ended" role="status">{ended}</p>{/if}

  <pre bind:this={box} class="mono selectable" aria-live="off">{shown.join("\n") ||
      (filter ? "Nothing matches your search." : "Waiting for log lines…")}</pre>
</dialog>

<style>
  dialog {
    width: min(1000px, calc(100vw - 48px));
    height: min(680px, calc(100vh - 48px));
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
    gap: var(--ps-space-3);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 35%);
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--ps-space-3);
    flex-wrap: wrap;
  }
  h2 {
    font-size: var(--ps-font-size-lg);
  }
  .tools {
    display: flex;
    gap: var(--ps-space-2);
    align-items: center;
    flex-wrap: wrap;
  }
  select,
  input[type="search"] {
    font: inherit;
    padding: 5px 8px;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
  }
  .check {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .ended {
    margin: 0;
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-warning-bg);
  }
  pre {
    flex: 1;
    margin: 0;
    overflow: auto;
    padding: var(--ps-space-3);
    background: var(--ps-surface-2);
    border-radius: var(--ps-radius-sm);
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
