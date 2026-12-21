import { isExactJsonCommandDraft, sanitizeCommandInput, sanitizeCommandLine } from "./commandInputSanitize";

type CommandKey = Pick<KeyboardEvent, "key"> &
  Partial<Pick<KeyboardEvent, "code" | "isComposing" | "keyCode" | "shiftKey" | "ctrlKey" | "metaKey" | "altKey">>;

export function isCommandImeKey({ key, isComposing, keyCode }: CommandKey): boolean {
  return key === "Process" || isComposing === true || keyCode === 229;
}

/** Leave real drafts, even whitespace, and text selections to the field. */
export function isEmptyCommandDraft({value,selectionStart,selectionEnd}:Pick<HTMLInputElement,"value"|"selectionStart"|"selectionEnd">):boolean {
  return value==="" && selectionStart===selectionEnd;
}

const punctuation: Record<string, [string, string]> = {
  Minus: ["-", "_"],
  Equal: ["=", "+"],
  Comma: [",", "<"],
  Period: [".", ">"],
  Slash: ["/", "?"],
  Semicolon: [";", ":"],
  Quote: ["'", '"'],
  BracketLeft: ["[", "{"],
  BracketRight: ["]", "}"],
  Backslash: ["\\", "|"],
  NumpadDecimal: [".", "."],
  NumpadAdd: ["+", "+"],
  NumpadSubtract: ["-", "-"],
  NumpadMultiply: ["*", "*"],
  NumpadDivide: ["/", "/"],
};

/** Respect the active ASCII keyboard layout; use physical codes only when the IME hides the key. */
export function commandPhysicalText(event: CommandKey, prefix = ""): string {
  if (event.ctrlKey || event.metaKey || event.altKey) return "";
  const { key, code = "", shiftKey = false } = event;
  if (!isCommandImeKey(event)) return key.length === 1
    ? isExactJsonCommandDraft(prefix + key) ? sanitizeCommandLine(key, prefix) : sanitizeCommandInput(key) : "";
  if (/^Key[A-Z]$/.test(code)) {
    const letter = code.slice(3);
    return shiftKey ? letter : letter.toLowerCase();
  }
  if (/^Digit[0-9]$/.test(code)) {
    const number = Number(code.slice(5));
    return sanitizeCommandInput(shiftKey ? ")!@#$%^&*("[number] : String(number));
  }
  if (/^Numpad[0-9]$/.test(code)) return code.slice(6);
  return sanitizeCommandLine(punctuation[code]?.[shiftKey ? 1 : 0] ?? "", prefix);
}
