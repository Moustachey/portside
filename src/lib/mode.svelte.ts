/**
 * Simple or Pro. No feature is Pro-only: Pro shows commands, raw output
 * and a denser layout first. Set from Settings by App.svelte.
 */
export const ui = $state({ pro: false });

export function applyMode(mode: "simple" | "pro") {
  ui.pro = mode === "pro";
  document.documentElement.dataset.mode = mode;
}
