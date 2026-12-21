import type { Theme } from "./api";

/**
 * "system" removes the attribute so CSS follows prefers-color-scheme
 * (and switches live when the OS changes). "light"/"dark" pin it.
 */
export function applyTheme(theme: Theme) {
  const root = document.documentElement;
  if (theme === "system") root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", theme);
}
