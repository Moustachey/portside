import { describe, expect, it } from "vitest";
import { projectTypeLabel } from "../src/lib/labels";

describe("projectTypeLabel", () => {
  it("uses friendly names", () => {
    expect(projectTypeLabel("laravel")).toBe("Laravel");
    expect(projectTypeLabel("TYPO3")).toBe("TYPO3");
  });
  it("falls back to PHP for an empty type", () => {
    expect(projectTypeLabel("")).toBe("PHP");
  });
  it("capitalises unknown types", () => {
    expect(projectTypeLabel("newthing")).toBe("Newthing");
  });
});
