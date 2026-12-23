<script lang="ts">
  import { onMount, tick } from "svelte";
  import { filterCommands, type Command } from "../lib/palette";

  let { commands, onClose }: { commands: Command[]; onClose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let input = $state<HTMLInputElement>();
  let query = $state("");
  let index = $state(0);
  const results = $derived(filterCommands(commands, query).slice(0, 50));

  $effect(() => {
    // A new search starts at the top.
    void query;
    index = 0;
  });

  async function scrollToActive() {
    await tick();
    document.getElementById(`cmd-${index}`)?.scrollIntoView({ block: "nearest" });
  }

  function choose(c: Command | undefined) {
    if (!c) return;
    dialog.close();
    c.run();
  }

  function keys(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      index = Math.min(index + 1, results.length - 1);
      scrollToActive();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      index = Math.max(index - 1, 0);
      scrollToActive();
    } else if (e.key === "Enter") {
      e.preventDefault();
      choose(results[index]);
    }
  }

  onMount(() => {
    dialog.showModal();
    input?.focus();
  });
</script>

<dialog bind:this={dialog} onclose={onClose} aria-label="Command palette" onclick={(e) => e.target === dialog && dialog.close()}>
  <input
    bind:this={input}
    bind:value={query}
    onkeydown={keys}
    placeholder="Type a site or an action"
    role="combobox"
    aria-expanded="true"
    aria-controls="cmd-list"
    aria-activedescendant={results.length ? `cmd-${index}` : undefined}
    autocomplete="off"
    spellcheck="false"
  />
  <ul id="cmd-list" role="listbox" aria-label="Commands">
    {#each results as c, i (c.id)}
      <li
        id="cmd-{i}"
        role="option"
        aria-selected={i === index}
        class={{ active: i === index }}
        onclick={() => choose(c)}
        onmousemove={() => (index = i)}
        onkeydown={() => {}}
      >
        <span>{c.label}</span>
        {#if c.hint}<span class="muted hint">{c.hint}</span>{/if}
      </li>
    {:else}
      <li class="muted empty" role="option" aria-selected="false">Nothing matches.</li>
    {/each}
  </ul>
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 48px));
    margin-top: 12vh;
    padding: 0;
    border: 1px solid var(--ps-border);
    border-radius: var(--ps-radius);
    background: var(--ps-surface);
    color: var(--ps-text);
    box-shadow: var(--ps-shadow);
    overflow: hidden;
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 35%);
  }
  input {
    width: 100%;
    font: inherit;
    font-size: var(--ps-font-size-lg);
    padding: var(--ps-space-3) var(--ps-space-4);
    border: 0;
    border-bottom: 1px solid var(--ps-border);
    background: var(--ps-surface);
    color: var(--ps-text);
    outline: none;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: var(--ps-space-1);
    max-height: 50vh;
    overflow: auto;
  }
  li {
    display: flex;
    justify-content: space-between;
    gap: var(--ps-space-3);
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    cursor: pointer;
  }
  li.active {
    background: var(--ps-surface-2);
    box-shadow: inset 3px 0 0 var(--ps-accent);
  }
  .hint {
    font-size: var(--ps-font-size-sm);
    white-space: nowrap;
  }
  .empty {
    cursor: default;
  }
</style>
