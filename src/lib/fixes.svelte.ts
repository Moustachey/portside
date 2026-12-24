// Runs fixes the person chooses, from Health, a failed job or a banner.
import { listen } from "@tauri-apps/api/event";
import { api, errorMessage, type FixId } from "./api";
import { jobs, type Job } from "./jobs.svelte";

const ENGINE_POLL_MS = 3000;
const ENGINE_TIMEOUT_MS = 180_000;

class Fixer {
  /** True while Portside waits for Docker to come up. */
  engineStarting = $state(false);
  /** Progress text while DDEV is being installed, e.g. "Downloading 42%". */
  installing = $state<string | null>(null);
  /** Progress text while the built-in engine is being set up. */
  engineInstalling = $state<string | null>(null);

  async listen() {
    await listen<{ stage: string; received: number; total: number | null }>("install://progress", (e) => {
      const { stage, received, total } = e.payload;
      const pct = total ? ` ${Math.round((received / total) * 100)}%` : "";
      const words: Record<string, string> = {
        checking: "Checking…",
        downloading: `Downloading${pct}`,
        verifying: "Checking download…",
        unpacking: "Setting up…",
        done: "Finishing…",
      };
      if (this.installing !== null) this.installing = words[stage] ?? "Working…";
    });
    await listen<{ stage: string }>("engine://progress", (e) => {
      const words: Record<string, string> = {
        downloading: "Downloading Linux…",
        importing: "Setting up Linux…",
        ddev: "Getting DDEV…",
        docker: "Installing Docker…",
        starting: "Starting Docker…",
        done: "Finishing…",
      };
      if (this.engineInstalling !== null) this.engineInstalling = words[e.payload.stage] ?? (e.payload.stage ? `${e.payload.stage}…` : "Working…");
    });
  }

  /** Set up Portside's built-in engine (Windows; macOS experimental). Takes a few minutes. */
  async installEngine() {
    if (this.engineInstalling !== null) return;
    this.engineInstalling = "Starting…";
    try {
      this.notify(await api.applyFix("install-built-in-engine"));
    } catch (e) {
      this.notify(errorMessage(e));
    } finally {
      this.engineInstalling = null;
      this.afterFix();
    }
  }

  /** Download DDEV into Portside's tools folder. */
  async installDdev() {
    if (this.installing !== null) return;
    this.installing = "Starting…";
    try {
      this.notify(await api.applyFix("install-ddev"));
    } catch (e) {
      this.notify(errorMessage(e));
    } finally {
      this.installing = null;
      this.afterFix();
    }
  }
  /** Set by App: go to the Health page. */
  openHealth: () => void = () => {};
  /** Set by App: refresh sites and health after a fix. */
  afterFix: () => void = () => {};
  /** Set by App: show a short message. */
  notify: (msg: string) => void = () => {};

  async run(fix: FixId, job?: Job) {
    if (fix === "open-health") return this.openHealth();
    if (fix === "retry") return job && this.retry(job);
    if (fix === "start-engine") return this.startEngine(job);
    if (fix === "install-ddev") return this.installDdev();
    if (fix === "install-built-in-engine") return this.installEngine();
    try {
      this.notify(await api.applyFix(fix));
    } catch (e) {
      this.notify(errorMessage(e));
    }
    this.afterFix();
  }

  async retry(job: Job) {
    jobs.remove(job.id);
    try {
      if (job.retry) {
        jobs.add(await job.retry(), job.title, { project: job.project, retry: job.retry });
        return;
      }
      if (!job.action) return;
      const started = await api.runAction(job.action, job.project);
      jobs.add(started, job.title, { action: job.action, project: job.project });
    } catch (e) {
      this.notify(errorMessage(e));
    }
  }

  /** Start the Docker app, then wait until it answers. A failed job that
   * asked for it is updated: it can be tried again now. */
  async startEngine(job?: Job) {
    if (this.engineStarting) return;
    this.engineStarting = true;
    try {
      this.notify(await api.applyFix("start-engine"));
      const until = Date.now() + ENGINE_TIMEOUT_MS;
      while (Date.now() < until) {
        await new Promise((r) => setTimeout(r, ENGINE_POLL_MS));
        if ((await api.engineStatus()).running) {
          this.notify("Docker is running.");
          if (job) jobs.engineBack(job.id);
          return;
        }
      }
      this.notify("Docker is taking a long time to start. Check its window for a message, then try again.");
    } catch (e) {
      this.notify(errorMessage(e));
    } finally {
      this.engineStarting = false;
      this.afterFix();
    }
  }
}

export const fixer = new Fixer();
