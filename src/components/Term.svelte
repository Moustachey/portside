<script lang="ts">
  import type { Snippet } from "svelte";
  import { GLOSSARY } from "../lib/glossary";

  // A word with a short explanation on hover or keyboard focus.
  let { word, children }: { word: string; children: Snippet } = $props();
  const meaning = $derived(GLOSSARY[word.toLowerCase()] ?? "");
  const id = `term-${Math.random().toString(36).slice(2, 9)}`;
  let open = $state(false);
</script>

{#if meaning}
  <span class="term">
    <button
      type="button"
      class="word"
      aria-describedby={id}
      onmouseenter={() => (open = true)}
      onmouseleave={() => (open = false)}
      onfocus={() => (open = true)}
      onblur={() => (open = false)}
      onkeydown={(e) => e.key === "Escape" && (open = false)}>{@render children()}</button
    >
    <span {id} role="tooltip" class={{ tip: true, open }}>{meaning}</span>
  </span>
{:else}
  {@render children()}
{/if}

<style>
  .term {
    position: relative;
    display: inline;
  }
  .word {
    all: unset;
    cursor: help;
    border-bottom: 1px dotted currentColor;
  }
  .word:focus-visible {
    outline: 2px solid var(--ps-accent);
    outline-offset: 2px;
    border-radius: 2px;
  }
  .tip {
    position: absolute;
    left: 0;
    top: calc(100% + 6px);
    z-index: 30;
    width: max-content;
    max-width: 280px;
    padding: var(--ps-space-2) var(--ps-space-3);
    border-radius: var(--ps-radius-sm);
    background: var(--ps-surface);
    color: var(--ps-text);
    border: 1px solid var(--ps-border);
    box-shadow: var(--ps-shadow);
    font-size: var(--ps-font-size-sm);
    font-weight: 400;
    line-height: 1.45;
    white-space: normal;
    visibility: hidden;
    opacity: 0;
  }
  .tip.open {
    visibility: visible;
    opacity: 1;
  }
</style>
