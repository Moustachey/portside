<script lang="ts">
  import { onMount, tick } from "svelte";

  // A short tour after setup: four stops, each pointing at the real control.
  // Skippable at any point, and shown once.
  let { modKey, onDone }: { modKey: string; onDone: () => void } = $props();

  const stops = $derived([
    { target: "new-site", title: "Make a site", text: "Start here for a new site. Pick a type, and Portside sets everything up." },
    { target: "search", title: "Find anything", text: `Press ${modKey}K to jump to a site or an action, like start, stop or open.` },
    { target: "nav-health", title: "Health", text: "If something isn't working, Health says what's wrong, with a button to fix it." },
    { target: "nav-settings", title: "Settings", text: "Change your preferences any time. You can run setup again from here too." },
  ]);
  let index = $state(0);
  let box = $state<{ top: number; left: number; width: number; height: number } | null>(null);
  let card = $state<HTMLDivElement>();
  const stop = $derived(stops[index]);

  async function place() {
    await tick();
    const el = document.querySelector<HTMLElement>(`[data-tour="${stop.target}"]`);
    if (!el) {
      box = null;
      return;
    }
    const r = el.getBoundingClientRect();
    box = { top: r.top, left: r.left, width: r.width, height: r.height };
    card?.focus();
  }

  // Next to the control, kept inside the window.
  const cardStyle = $derived.by(() => {
    if (!box) return "top: 40%; left: 50%; transform: translateX(-50%)";
    const w = 300;
    const left = Math.min(Math.max(12, box.left), window.innerWidth - w - 12);
    const below = box.top + box.height + 12;
    const top = below + 160 > window.innerHeight ? Math.max(12, box.top - 172) : below;
    return `top: ${top}px; left: ${left}px; width: ${w}px`;
  });

  function next() {
    if (index < stops.length - 1) {
      index += 1;
      place();
    } else {
      onDone();
    }
  }

  function keys(e: KeyboardEvent) {
    if (e.key === "Escape") onDone();
    else if (e.key === "ArrowRight" || e.key === "Enter") next();
    else if (e.key === "ArrowLeft" && index > 0) {
      index -= 1;
      place();
    }
  }

  onMount(() => {
    // Wait a moment so the page has laid out.
    const t = setTimeout(place, 300);
    const onResize = () => place();
    window.addEventListener("resize", onResize);
    return () => {
      clearTimeout(t);
      window.removeEventListener("resize", onResize);
    };
  });
</script>

<div class="veil" aria-hidden="true"></div>
{#if box}
  <div class="ring" style="top: {box.top - 4}px; left: {box.left - 4}px; width: {box.width + 8}px; height: {box.height + 8}px" aria-hidden="true"></div>
{/if}
<div
  class="card tour"
  bind:this={card}
  style={cardStyle}
  role="dialog"
  aria-modal="true"
  aria-labelledby="tour-title"
  aria-describedby="tour-text"
  tabindex="-1"
  onkeydown={keys}
>
  <p class="count muted">{index + 1} of {stops.length}</p>
  <h2 id="tour-title">{stop.title}</h2>
  <p id="tour-text">{stop.text}</p>
  <div class="buttons">
    <button class="btn btn-ghost" onclick={onDone}>Skip tour</button>
    <button class="btn btn-primary" onclick={next}>{index < stops.length - 1 ? "Next" : "Done"}</button>
  </div>
</div>

<style>
  .veil {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 25%);
    z-index: 50;
  }
  .ring {
    position: fixed;
    border: 2px solid var(--ps-accent);
    border-radius: var(--ps-radius-sm);
    box-shadow: 0 0 0 4px var(--ps-accent-soft);
    z-index: 51;
    pointer-events: none;
  }
  .tour {
    position: fixed;
    z-index: 52;
    padding: var(--ps-space-4);
    box-shadow: var(--ps-shadow);
    outline: none;
  }
  h2 {
    font-size: var(--ps-font-size-lg);
    margin: 0 0 var(--ps-space-2);
  }
  p {
    margin: 0 0 var(--ps-space-2);
  }
  .count {
    font-size: var(--ps-font-size-sm);
  }
  .buttons {
    display: flex;
    justify-content: space-between;
    margin-top: var(--ps-space-3);
  }
</style>
