// Tracks long-running DDEV commands and their streamed output.
import { listen } from "@tauri-apps/api/event";
import type { Action, Explanation, JobStarted } from "./api";

export interface Job {
  id: number;
  title: string;
  command: string;
  lines: { stream: "stdout" | "stderr"; line: string }[];
  status: "running" | "succeeded" | "failed" | "cancelled";
  project?: string;
  /** What was run, so the job can be retried. */
  action?: Action;
  /** Custom retry, for jobs that aren't a single action (e.g. new sites). */
  retry?: () => Promise<JobStarted>;
  /** Plain-English reason, set when the job failed. */
  explanation?: Explanation;
}

const MAX_LINES = 2000;

class JobStore {
  jobs = $state<Job[]>([]);
  private onFinished: ((job: Job) => void)[] = [];

  get running() {
    return this.jobs.filter((j) => j.status === "running");
  }

  add(started: JobStarted, title: string, opts: { action?: Action; project?: string; retry?: () => Promise<JobStarted> } = {}) {
    this.jobs.unshift({
      id: started.jobId,
      title,
      command: started.command,
      lines: [],
      status: "running",
      ...opts,
    });
    this.jobs = this.jobs.slice(0, 20);
  }

  /** Docker is running again: a job that failed because it wasn't now
   * says so, and offers to try again where it can be retried. */
  engineBack(id: number) {
    const job = this.jobs.find((j) => j.id === id);
    if (!job || job.status !== "failed") return;
    const canRetry = !!(job.retry || job.action);
    job.explanation = {
      title: "Docker is running now",
      detail: canRetry
        ? "Try again to finish."
        : "You can run it again now.",
      fix: canRetry ? "retry" : null,
    };
  }

  /** Drop a finished job, e.g. when it's replaced by a retry. */
  remove(id: number) {
    this.jobs = this.jobs.filter((j) => j.id !== id || j.status === "running");
  }

  isBusy(project: string) {
    return this.jobs.some((j) => j.status === "running" && (j.project === project || !j.project));
  }

  /** Call `cb` when any job finishes. Returns a function that stops it. */
  whenFinished(cb: (job: Job) => void) {
    this.onFinished.push(cb);
    return () => {
      this.onFinished = this.onFinished.filter((f) => f !== cb);
    };
  }

  async listen() {
    await listen<{ jobId: number; stream: "stdout" | "stderr"; line: string }>("job://output", (e) => {
      const job = this.jobs.find((j) => j.id === e.payload.jobId);
      if (!job) return;
      job.lines.push({ stream: e.payload.stream, line: e.payload.line });
      if (job.lines.length > MAX_LINES) job.lines.splice(0, job.lines.length - MAX_LINES);
    });
    await listen<{ jobId: number; success: boolean; cancelled: boolean; explanation: Explanation | null }>("job://finished", (e) => {
      const job = this.jobs.find((j) => j.id === e.payload.jobId);
      if (!job) return;
      job.status = e.payload.cancelled ? "cancelled" : e.payload.success ? "succeeded" : "failed";
      job.explanation = e.payload.explanation ?? undefined;
      for (const cb of this.onFinished) cb(job);
    });
  }
}

export const jobs = new JobStore();
