// Guards for files that are published on GitHub.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

const root = join(__dirname, "..");
const PRIVATE = ["CLAUDE.md", "docs/PRODUCT_BRIEF.md", "docs/DECISIONS.md", "private"];
const SKIP_DIRS = new Set(["node_modules", "target", "dist", "gen", "icons", ".git", "private"]);
const TEXT = /\.(md|ts|svelte|rs|json|toml|yml|yaml|sh|ps1|css|html|mjs|js)$/;

function publicFiles(dir = root): string[] {
  const out: string[] = [];
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    const rel = relative(root, path).replaceAll("\\", "/");
    if (SKIP_DIRS.has(name) || PRIVATE.includes(rel) || name === "package-lock.json") continue;
    if (statSync(path).isDirectory()) out.push(...publicFiles(path));
    else if (TEXT.test(name)) out.push(rel);
  }
  return out;
}

const files = publicFiles();

describe("public files", () => {
  it("finds files to check", () => {
    expect(files.length).toBeGreaterThan(20);
  });

  it("use no em dashes", () => {
    const bad = files.filter((f) => readFileSync(join(root, f), "utf8").includes("\u2014"));
    expect(bad).toEqual([]);
  });

  it("never point at private files", () => {
    const names = ["PRODUCT_BRIEF", "DECISIONS.md", "INTERNAL_ROADMAP", "the brief"];
    const bad = files.filter((f) => {
      if (f === "tests/public-files.test.ts") return false;
      const text = readFileSync(join(root, f), "utf8");
      return names.some((n) => text.includes(n));
    });
    expect(bad).toEqual([]);
  });

  it("keep private files git-ignored", () => {
    const ignore = readFileSync(join(root, ".gitignore"), "utf8");
    for (const p of ["CLAUDE.md", "docs/PRODUCT_BRIEF.md", "docs/DECISIONS.md", "private/", "*.key", ".env"]) {
      expect(ignore).toContain(p);
    }
  });
});
