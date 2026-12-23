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

/** Accent colour from Settings; "blue" is the built-in default. */
export function applyAccent(accent: string) {
  const root = document.documentElement;
  if (!accent || accent === "blue") root.removeAttribute("data-accent");
  else root.setAttribute("data-accent", accent);
}

/** The person's own CSS, added after Portside's styles. */
export function applyCustomCss(css: string) {
  let el = document.getElementById("portside-custom-css") as HTMLStyleElement | null;
  if (!css.trim()) {
    el?.remove();
    return;
  }
  if (!el) {
    el = document.createElement("style");
    el.id = "portside-custom-css";
    document.head.appendChild(el);
  }
  el.textContent = css;
}
