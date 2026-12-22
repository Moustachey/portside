<script lang="ts">
  // Status is shown with a shape + text + colour, never colour alone.
  let { status }: { status: string } = $props();

  const normalised = $derived(status.toLowerCase());
  const kind = $derived(
    normalised.startsWith("running")
      ? "running"
      : normalised.startsWith("paused")
        ? "paused"
        : normalised.startsWith("stopped") || normalised === ""
          ? "stopped"
          : normalised.startsWith("starting") || normalised.startsWith("working")
            ? "paused"
            : "error",
  );
  // DDEV's own words, in plain English.
  const WORDS: Record<string, string> = {
    unhealthy: "Not responding",
    starting: "Starting…",
    working: "Working…",
    "dir missing": "Folder missing",
    "does not exist": "Folder missing",
  };
  const label = $derived(
    kind === "running"
      ? "Running"
      : kind === "stopped"
        ? "Stopped"
        : (Object.entries(WORDS).find(([k]) => normalised.startsWith(k))?.[1] ??
          (normalised.startsWith("paused") ? "Paused" : status)),
  );
</script>

<span class="badge {kind}">
  <span class="dot" aria-hidden="true"></span>
  {label}
</span>

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--ps-font-size-sm);
    font-weight: 500;
    color: var(--ps-text-muted);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: currentColor;
  }
  .running {
    color: var(--ps-running);
  }
  .paused {
    color: var(--ps-paused);
  }
  .paused .dot {
    border-radius: 1px;
  }
  .stopped .dot {
    background: transparent;
    border: 2px solid currentColor;
  }
  .error {
    color: var(--ps-error);
  }
  .error .dot {
    border-radius: 0;
    transform: rotate(45deg);
  }
</style>
