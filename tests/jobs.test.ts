import { beforeEach, describe, expect, it, vi } from "vitest";

// Capture the event handlers the job store registers.
const handlers: Record<string, (e: { payload: unknown }) => void> = {};
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, cb: (e: { payload: unknown }) => void) => {
    handlers[name] = cb;
    return () => {};
  },
}));

const { jobs } = await import("../src/lib/jobs.svelte");
await jobs.listen();

function finish(jobId: number, success: boolean, cancelled = false) {
  handlers["job://finished"]({ payload: { jobId, success, cancelled, explanation: null } });
}

describe("job store", () => {
  beforeEach(() => {
    jobs.jobs = [];
  });

  it("tracks a job from start to success", () => {
    jobs.add({ jobId: 1, command: "ddev start a" }, "Starting a", { project: "a" });
    expect(jobs.isBusy("a")).toBe(true);
    expect(jobs.isBusy("b")).toBe(false);
    handlers["job://output"]({ payload: { jobId: 1, stream: "stdout", line: "ok" } });
    finish(1, true);
    expect(jobs.jobs[0].status).toBe("succeeded");
    expect(jobs.jobs[0].lines).toEqual([{ stream: "stdout", line: "ok" }]);
    expect(jobs.isBusy("a")).toBe(false);
  });

  it("marks cancelled jobs as cancelled, not failed", () => {
    jobs.add({ jobId: 2, command: "ddev start a" }, "Starting a", { project: "a" });
    finish(2, false, true);
    expect(jobs.jobs[0].status).toBe("cancelled");
  });

  it("a job with no project blocks every site", () => {
    jobs.add({ jobId: 3, command: "ddev stop a b" }, "Stopping all");
    expect(jobs.isBusy("anything")).toBe(true);
  });

  it("keeps at most 20 jobs and 2000 lines per job", () => {
    for (let i = 0; i < 25; i++) jobs.add({ jobId: 100 + i, command: "x" }, "x");
    expect(jobs.jobs.length).toBe(20);
    for (let i = 0; i < 2100; i++) handlers["job://output"]({ payload: { jobId: 124, stream: "stdout", line: String(i) } });
    const job = jobs.jobs.find((j) => j.id === 124)!;
    expect(job.lines.length).toBe(2000);
    expect(job.lines[0].line).toBe("100");
  });

  it("remove never drops a running job", () => {
    jobs.add({ jobId: 4, command: "x" }, "x");
    jobs.remove(4);
    expect(jobs.jobs.length).toBe(1);
    finish(4, false);
    jobs.remove(4);
    expect(jobs.jobs.length).toBe(0);
  });
});
