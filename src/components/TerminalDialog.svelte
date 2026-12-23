<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { Terminal } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import "@xterm/xterm/css/xterm.css";
  import { api, errorMessage, type Project } from "../lib/api";

  // A terminal inside the site's web container (`ddev ssh`). Optional:
  // nothing in Portside needs it.
  let { project, onClose }: { project: Project; onClose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let host: HTMLDivElement;
  let error = $state<string | null>(null);
  let ended = $state(false);

  const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

  onMount(() => {
    dialog.showModal();
    const term = new Terminal({
      fontFamily: css("--ps-font-mono") || "monospace",
      fontSize: 13,
      cursorBlink: true,
      theme: { background: css("--ps-surface-2"), foreground: css("--ps-text"), cursor: css("--ps-accent") },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host);
    fit.fit();
    let id: number | null = null;
    const stops: (() => void)[] = [];

    (async () => {
      stops.push(
        await listen<{ id: number; data: string }>("term://data", (e) => {
          if (e.payload.id === id) term.write(e.payload.data);
        }),
      );
      stops.push(
        await listen<{ id: number }>("term://ended", (e) => {
          if (e.payload.id === id) ended = true;
        }),
      );
      try {
        id = await api.termOpen(project.name, term.cols, term.rows);
        term.focus();
      } catch (e) {
        error = errorMessage(e);
      }
    })();

    const input = term.onData((d) => {
      if (id !== null) api.termWrite(id, d).catch(() => {});
    });
    let frame = 0;
    const refit = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (!host.clientWidth || !host.clientHeight) return;
        fit.fit();
        if (id !== null) api.termResize(id, term.cols, term.rows).catch(() => {});
      });
    };
    const resize = new ResizeObserver(refit);
    window.addEventListener("resize", refit);
    resize.observe(host);

    return () => {
      resize.disconnect();
      window.removeEventListener("resize", refit);
      cancelAnimationFrame(frame);
      input.dispose();
      stops.forEach((s) => s());
      if (id !== null) api.termClose(id).catch(() => {});
      term.dispose();
    };
  });
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="term-title">
  <header>
    <h2 id="term-title">Terminal <span class="muted">{project.name}</span></h2>
    <button class="btn" onclick={() => dialog.close()}>Close</button>
  </header>
  <p class="muted small">Inside the site's web server, in its files. Type exit or close this to end it.</p>
  {#if error}<p class="warn" role="alert">{error}</p>{/if}
  {#if ended}<p class="muted small" role="status">The session ended. Close this window to start again.</p>{/if}
  <div class="term">
    <!-- xterm sizes itself to this box; the padding stays on the outer one. -->
    <div class="screen" bind:this={host}></div>
  </div>
</dialog>

<style>
  dialog {
    width: min(960px, calc(100vw - 48px));
    height: min(600px, calc(100vh - 48px));
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius);
    background: var(--ps-surface);
    color: var(--ps-text);
    padding: var(--ps-space-4);
    box-shadow: var(--ps-shadow);
  }
  dialog[open] {
    box-sizing: border-box;
    display: flex;
    overflow: hidden;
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
  }
  h2 {
    font-size: var(--ps-font-size-lg);
  }
  p {
    margin: 0;
  }
  .small {
    font-size: var(--ps-font-size-sm);
  }
  .term {
    flex: 1;
    min-height: 0;
    min-width: 0;
    display: flex;
    padding: var(--ps-space-2);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface-2);
    overflow: hidden;
  }
  .screen {
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .screen :global(.xterm),
  .screen :global(.xterm-viewport) {
    height: 100%;
  }
  .screen :global(.xterm-viewport) {
    background: transparent !important;
  }
  .warn {
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-error-bg);
    color: var(--ps-error);
  }
</style>
