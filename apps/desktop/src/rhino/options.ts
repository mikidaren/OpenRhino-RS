/**
 * Rhino alias text import/export helpers (Wave Q-22B).
 *
 * Rhino exports its command aliases as a plain-text file with one
 * `alias=macro` pair per line, e.g.
 *
 *   m=Move
 *   cp=Copy
 *
 * `formatRhinoAliasText` writes exactly that shape (sorted by alias so the
 * file is stable between saves). `parseRhinoAliasText` is deliberately
 * forgiving: real-world alias files found in the wild also use whitespace,
 * tab, comma or `->` separators, leading `!` (the Rhino "run macro"
 * prefix) and `#`/`;` comment lines. Accepting all of those keeps an
 * exported-then-edited-by-hand file round-trippable.
 */

/** One alias macro per line: `alias=macro`. Keys keep their original case. */
export function formatRhinoAliasText(customAliases: Record<string, string>): string {
  const entries = Object.entries(customAliases ?? {})
    .map(([alias, macro]) => [alias.trim(), String(macro ?? "").trim()] as const)
    .filter(([alias, macro]) => alias.length > 0 && macro.length > 0)
    .sort(([a], [b]) => a.toLowerCase().localeCompare(b.toLowerCase()));
  if (entries.length === 0) return "";
  return entries.map(([alias, macro]) => `${alias}=${macro}`).join("\n") + "\n";
}

function stripSurroundingQuotes(value: string): string {
  const trimmed = value.trim();
  if (trimmed.length >= 2) {
    const first = trimmed[0];
    const last = trimmed[trimmed.length - 1];
    if ((first === '"' && last === '"') || (first === "'" && last === "'")) {
      return trimmed.slice(1, -1).trim();
    }
  }
  return trimmed;
}

/**
 * Parse Rhino-style alias text into a `Record<alias, macro>`.
 *
 * Accepts `alias=macro`, `alias macro`, `alias<TAB>macro`,
 * `alias,macro` and `alias -> macro` lines. Blank lines and lines
 * starting with `#` or `;` are ignored, as are lines without a macro.
 * A leading `!` on the macro (Rhino's macro prefix) is preserved, and
 * when an alias appears twice the later definition wins — matching how
 * Rhino resolves duplicate alias lines.
 */
export function parseRhinoAliasText(text: string): Record<string, string> {
  const aliases: Record<string, string> = {};
  if (!text) return aliases;
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line.length === 0) continue;
    if (line.startsWith("#") || line.startsWith(";")) continue;

    let alias = "";
    let macro = "";
    const arrowAt = line.indexOf("->");
    const equalsAt = line.indexOf("=");
    if (arrowAt >= 0) {
      alias = line.slice(0, arrowAt).trim();
      macro = line.slice(arrowAt + 2).trim();
    } else if (equalsAt > 0) {
      alias = line.slice(0, equalsAt).trim();
      macro = line.slice(equalsAt + 1).trim();
    } else {
      const match = /^(\S+)[\s,]+(.+)$/.exec(line);
      if (!match) continue;
      alias = match[1].trim();
      macro = match[2].trim();
    }

    // Rhino alias macros may be written quoted in hand-edited files.
    macro = stripSurroundingQuotes(macro);
    // Drop a trailing comment that was separated by `;`.
    const commentAt = macro.indexOf(";");
    if (commentAt > 0) macro = macro.slice(0, commentAt).trim();
    macro = stripSurroundingQuotes(macro);

    if (alias.length === 0 || macro.length === 0) continue;
    // Alias names are single tokens (letters, digits, _ - . are typical);
    // anything with interior whitespace is not a usable alias line.
    if (/\s/.test(alias)) continue;
    aliases[alias] = macro;
  }
  return aliases;
}
