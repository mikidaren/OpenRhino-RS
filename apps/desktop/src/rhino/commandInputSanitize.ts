// Physical keys and command names use printable ASCII. Committed argument
// text has a separate, context-aware path so literal object names survive.
/** Characters REMOVED from command input: anything that is not printable
 *  English ASCII needed by Rhino commands/macros. */
export const COMMAND_INPUT_FILTER = /[^A-Za-z0-9_.,=@:\-+/*?();!|"'#\\ ]/g;

/** Strip every character outside the English-printable macro set. */
export function sanitizeCommandInput(raw: string): string {
  if (typeof raw !== "string") return "";
  return raw.replace(COMMAND_INPUT_FILTER, "");
}

/** These kernel commands take one literal JSON object, not Rhino macro syntax. */
export function isExactJsonCommandDraft(text: string): boolean {
  if (typeof text !== "string") return false;
  return /^\s*[!_]*(?:Loft|ExtrudeCrv|PlanarSrf)\s+\{/i.test(text);
}

/** Keep JSON syntax unmodified. Layout whitespace outside strings can fit on
 * the command line; a raw newline/tab inside a string is invalid JSON. */
function singleLineJsonDraft(raw: string, prefix: string): string {
  if (typeof raw !== "string") raw = "";
  if (typeof prefix !== "string") prefix = "";
  let inString = false, escaped = false, result = "";
  const consume = (text: string, write: boolean) => {
    for (const ch of text) {
      if (ch === "\r" || ch === "\n" || ch === "\t") {
        if (inString) return false;
        if (write) result += " ";
        continue;
      }
      if (write) result += ch;
      if (escaped) escaped = false;
      else if (inString && ch === "\\") escaped = true;
      else if (ch === '"') inString = !inString;
    }
    return true;
  };
  return consume(prefix, false) && consume(raw, true) ? result : "";
}

/** Filter committed text, not live IME events. The preceding caret context
 * matters when pasting only the value after e.g. "SelName Name=". */
export function sanitizeCommandLine(raw: string, prefix = ""): string {
  if (typeof raw !== "string") raw = "";
  if (typeof prefix !== "string") prefix = "";
  if (isExactJsonCommandDraft(prefix + raw)) return singleLineJsonDraft(raw, prefix);
  if (!/[^\x00-\x7f]/.test(raw)) return sanitizeCommandInput(raw);
  let started = false, args = false, escaped = false, quote = "", result = "";
  const consume = (text: string, emit: boolean) => {
    for (const ch of text) {
      const ascii = ch.charCodeAt(0) < 128;
      if (ascii ? !sanitizeCommandInput(ch) : !args || /[\p{C}\p{Z}]/u.test(ch)) continue;
      if (emit) result += ch;
      if (escaped) { escaped = false; continue; }
      if (quote) {
        if (ch === "\\") escaped = true;
        else if (ch === quote) quote = "";
      } else if (ch === ";") {
        started = args = false;
      } else if (ch === " ") {
        args = started;
      } else {
        started = true;
        if (ch === '"' || ch === "'") quote = ch;
      }
    }
  };
  consume(prefix, false);
  consume(raw, true);
  return result;
}

/** Strip unquoted `#...` and `//...` comments from a single pasted macro line. */
function stripUnquotedComment(line: string): string {
  if (typeof line !== "string") return "";
  let quote = "";
  let escaped = false;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i] as string;
    if (escaped) {
      escaped = false;
      continue;
    }
    if (quote) {
      if (ch === "\\") escaped = true;
      else if (ch === quote) quote = "";
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
    } else if ((i === 0 || /\s/.test(line[i - 1]!)) && (ch === "#" || (ch === "/" && line[i + 1] === "/"))) {
      if (ch === "#") {
        const rest = line.slice(i + 1);
        const hexMatch = rest.match(/^([0-9a-fA-F]{6})(?![0-9a-fA-F])/);
        if (hexMatch) continue;
      }
      return line.slice(0, i);
    }
  }
  return line;
}

/**
 * Normalize pasted multi-line text for the command line: CRLF/CR/LF line
 * breaks become the Rhino macro separator `; `, repeated empty lines
 * collapse to a single separator, and command names remain ASCII. A single trailing line break does not leave a
 * dangling separator.
 */
export function normalizePastedCommandText(raw: string, prefix = ""): string {
  if (typeof raw !== "string") raw = "";
  if (typeof prefix !== "string") prefix = "";
  if (isExactJsonCommandDraft(prefix + raw)) return singleLineJsonDraft(raw, prefix);
  const lines = raw
    .split(/\r\n|\r|\n/)
    .map((line) => stripUnquotedComment(line))
    .filter((line) => line.trim().length > 0);
  const joined = sanitizeCommandLine(lines.join("; "), prefix);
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
  if (typeof text !== "string") return false;
  const safeCaret = typeof caretPos === "number" && Number.isFinite(caretPos) ? caretPos : undefined;
  const end = safeCaret === undefined
    ? text.length
    : Math.max(0, Math.min(text.length, safeCaret));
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
  if (typeof text !== "string") return false;
  if (!text.trim()) return false;
  return text.includes(";") || /[\r\n]/.test(text) || /\s/.test(text.trim());
}
