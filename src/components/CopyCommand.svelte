<script lang="ts">
  import { copyText } from "../lib/clipboard";

  // "Copy as DDEV command": the CLI is always one click away.
  let { command }: { command: string } = $props();
  let copied = $state(false);

  async function copy() {
    copied = await copyText(command);
    if (copied) setTimeout(() => (copied = false), 1500);
  }
</script>

<button class="btn btn-ghost mono copy" onclick={copy} title="Copy as DDEV command" aria-label="Copy command: {command}">
  <span class="cmd">$ {command}</span>
  <span class="hint" aria-live="polite">{copied ? "Copied" : "Copy"}</span>
</button>

<style>
  .copy {
    padding: 2px 8px;
    gap: 10px;
    max-width: 100%;
    text-align: left;
  }
  .cmd {
    color: var(--ps-text-muted);
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .hint {
    font-family: var(--ps-font-sans);
    font-size: 11px;
    color: var(--ps-accent);
  }
</style>
