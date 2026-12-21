import { mount } from "svelte";
import "./styles/tokens.css";
import "./styles/base.css";
import App from "./App.svelte";
import { api } from "./lib/api";

// Send window errors to Portside's log file, so they're in diagnostics.
window.addEventListener("error", (e) => {
  api.frontendLog(`${e.message} at ${e.filename}:${e.lineno}`).catch(() => {});
});
window.addEventListener("unhandledrejection", (e) => {
  api.frontendLog(`Unhandled: ${String(e.reason)}`).catch(() => {});
});

const app = mount(App, { target: document.getElementById("app")! });

export default app;
