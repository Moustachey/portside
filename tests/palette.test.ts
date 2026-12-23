import { describe, expect, it } from "vitest";
import { filterCommands, type Command } from "../src/lib/palette";

const cmd = (label: string, hint?: string, keywords?: string): Command => ({
  id: label,
  label,
  hint,
  keywords,
  run: () => {},
});

describe("filterCommands", () => {
  const list = [cmd("Go to Health", "Go to"), cmd("Open site", "blog", "browser"), cmd("Stop", "blog"), cmd("Open site", "shop")];

  it("keeps everything for an empty query", () => {
    expect(filterCommands(list, "  ")).toHaveLength(4);
  });

  it("needs every word, across label, hint and keywords", () => {
    expect(filterCommands(list, "open shop").map((c) => c.hint)).toEqual(["shop"]);
    expect(filterCommands(list, "browser").map((c) => c.hint)).toEqual(["blog"]);
    expect(filterCommands(list, "nothing")).toEqual([]);
  });

  it("puts labels that start with the query first", () => {
    expect(filterCommands(list, "blog s").map((c) => c.label)).toEqual(["Open site", "Stop"]);
    expect(filterCommands(list, "st").map((c) => c.label)[0]).toBe("Stop");
  });
});
