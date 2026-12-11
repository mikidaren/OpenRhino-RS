/*
 * Shared Rhino command-line input hygiene (Wave Q-19B).
 *
 * The command line is strictly English printable ASCII: CJK / IME
 * composition output and any other non-ASCII characters are stripped,
 * while every character a Rhino macro can contain — including the macro
 * separator `;`, quotes, `#` comments, backslashes and literal spaces
 * inside quoted arguments — survives untouched. CommandBar and its tests
 * share this module so the filter can never drift between call sites.
 */

/** Characters REMOVED from command input: anything that is not printable
 *  English ASCII needed by Rhino commands/macros. */
export const COMMAND_INPUT_FILTER = /[^A-Za-z0-9_.,=@:\-+/*?();!"'#\\ ]/g;

/** Strip every character outside the English-printable macro set. */
export function sanitizeCommandInput(raw: string): string {
  return raw.replace(COMMAND_INPUT_FILTER, "");
}

/**
 * Normalize pasted multi-line text for the command line: CRLF/CR/LF line
 * breaks become the Rhino macro separator `; `, repeated empty lines
 * collapse to a single separator, and the result is sanitized to the
 * English-printable set. A single trailing line break does not leave a
 * dangling separator.
 */
export function normalizePastedCommandText(raw: string): string {
  const lines = raw.split(/\r\n|\r|\n/).filter((line) => line.trim().length > 0);
  const joined = sanitizeCommandInput(lines.join("; "));
  const collapsed = joined.replace(/(\s*;\s*)+/g, "; ").trim();
  return collapsed.replace(/^;\s*/, "").replace(/\s*;$/, "");
}

/**
 * True when the caret sits inside an unclosed single/double quote (so a
 * literal space must be inserted instead of confirming the command).
 * Backslash-escaped quotes do not close the quote. Only the text before
 * `caretPos` (or the whole string) is considered.
 */
export function isInsideUnclosedQuote(text: string, caretPos?: number): boolean {
  const end = caretPos === undefined
    ? text.length
    : Math.max(0, Math.min(text.length, caretPos));
  let quote: string | null = null;
  let escaped = false;
  for (let i = 0; i < end; i += 1) {
    const ch = text[i] as string;
    if (escaped) {
      escaped = false;
      continue;
    }
    if (quote !== null && ch === "\\") {
      escaped = true;
      continue;
    }
    if (quote === null && (ch === '"' || ch === "'")) {
      quote = ch;
    } else if (quote !== null && ch === quote) {
      quote = null;
    }
  }
  return quote !== null;
}

/** True for input that must be passed to the runner verbatim as a macro:
 *  it contains the `;` separator or whitespace-separated arguments. */
export function isMacroLikeInput(text: string): boolean {
  if (!text.trim()) return false;
  return text.includes(";") || /[\r\n]/.test(text) || /\s/.test(text.trim());
}
