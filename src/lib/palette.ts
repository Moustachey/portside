/** One thing the command palette can do. */
export interface Command {
  id: string;
  label: string;
  /** Shown on the right, e.g. the site name or "Go to". */
  hint?: string;
  /** Extra words that match, e.g. "browser" for Open site. */
  keywords?: string;
  run: () => void;
}

/**
 * Commands matching `query`, best first. Every word of the query must
 * appear in the label, hint or keywords (any case). Labels that start
 * with the first word come first, then labels containing it, then the
 * original order.
 */
export function filterCommands(commands: Command[], query: string): Command[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return commands;
  const scored = commands
    .map((c, i) => {
      const label = c.label.toLowerCase();
      const text = `${label} ${c.hint ?? ""} ${c.keywords ?? ""}`.toLowerCase();
      if (!words.every((w) => text.includes(w))) return null;
      const score = label.startsWith(words[0]) ? 0 : label.includes(words[0]) ? 1 : 2;
      return { c, i, score };
    })
    .filter((x): x is { c: Command; i: number; score: number } => x !== null);
  scored.sort((a, b) => a.score - b.score || a.i - b.i);
  return scored.map((x) => x.c);
}
