import {pencilSurfacePrompt} from "../app/pencilSurfacePrompt";
import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import { Check, ChevronDown, ChevronUp, History, Terminal, Trash2, X } from "lucide-react";
import { ImportWarnings } from "./ImportWarnings";
import { commandOptionLabel, commandSummary, localizeCommandText } from "./commandLineLocale";
import { useRhinoCommandCopy } from "./commandCopyPresentation";
import type { CommandLogEntry, InteractiveSessionState } from "../types/blueprint";
import {
  findCommandSpec,
  formatCommandOptions,
} from "../rhino/commands";
import type { RhinoCommandContext, RhinoCommandSpec } from "../rhino/commands";
import {
  isInsideUnclosedQuote,
  isExactJsonCommandDraft,
  normalizePastedCommandText,
  sanitizeCommandInput,
  sanitizeCommandLine,
} from "../rhino/commandInputSanitize";
import { suggestSketchupCommands,suggestRhinoCommands } from "../rhino/sketchSuperLine";
import {
  loadCommandUsage,
  rankSuggestedCommands,
  recordCommandUsage,
  resolveFastAutocompleteCommand,
} from "../rhino/commandAutocompleteRank";
import { commandPhysicalText, isCommandImeKey, isEmptyCommandDraft } from "../rhino/commandPhysicalKeys";
import { t } from "../i18n/index";
import type { AppLanguage } from "../i18n/index";

export interface ActivePromptState {
  isCurrent?: () => boolean;
  staleMessage?: string;
  submitText?: (text:string) => void;
  spec: RhinoCommandSpec;
  values: Record<string, string>;
}

export interface CommandBarProps {
  measurementMode?: boolean;
  historyDisclosure?: {expanded:boolean; toggle():void};
  exactAuthority?: boolean;
  language?: AppLanguage;
  logs: CommandLogEntry[];
  activePrompt: ActivePromptState | null;
  lastCommand: string | null;
  disabled?: boolean;
  focusRequest?: { seq: number; seedText?: string };
  onExecuteRaw: (raw: string) => void | Promise<void>;
  onUpdatePromptOption: (key: string, value: string) => void;
  onAcceptPrompt: (text?: string) => void | Promise<void>;
  onCancelPrompt: () => void;
  onRepeatLast: () => void;
  onClearLogs?: () => void;
  onSubDTabToggle?: () => void;
  customAliases?: Record<string, string>;
  interactiveSession?: InteractiveSessionState | null;
  onInteractiveText?: (raw: string) => void;
  onInteractiveOptionClick?: (key: string) => void;
  onInteractiveCancel?: () => void;
}

export function dispatchCommandLineWithFocus(raw:string,focusInput:()=>void,execute:(raw:string)=>void|Promise<void>){
  // The command may deliberately transfer focus to a viewport picker.
  // Prepare ordinary command-line focus first instead of taking it back.
  focusInput();
  void execute(raw);
}

/** Shared confirmation for typed input while a viewport command owns the line. */
export function dispatchInteractiveCommandDraft(
  raw: string, cancel: () => void, run: (raw: string) => void, submit: (raw: string) => unknown,
) {
  const trimmed = raw.trim();
  if (trimmed.startsWith("!")) {
    cancel();
    run(trimmed.slice(1).trim());
  } else submit(raw);
}

const INTERACTIVE_BARE_EXACT_COMMANDS = new Set([
  "Line", "Polyline", "Rectangle", "Circle", "Arc", "NurbsCurve",
  "Move", "Copy", "Rotate", "Rotate3D", "Scale", "Scale1D", "Scale2D", "Mirror",
  "ExtrudeCrv", "Offset", "Split", "Angle", "Revolve", "JoinCurves", "ChangeDegree",
  "Make2D", "Export3DM", "ExportSTEP",
]);

/** Exact commands take compound text input only for CLI-only specs or once
 * the user has already typed whitespace after an interactive command name.
 * Bare interactive commands keep Rhino's Space-to-run gesture. */
function resolveExactArgumentDraft(
  text: string, context?: RhinoCommandContext, aliases?: Record<string, string>, inputOwned = false,
): RhinoCommandSpec | undefined {
  if (inputOwned || context?.authority !== "exactV2" || text.includes(";")) return undefined;
  const name = text.trimStart().split(/\s/, 1)[0]?.replace(/^[!_]+/, "") ?? "";
  const spec = findCommandSpec(name, aliases, context);
  if (!spec) return undefined;
  const isCompound = spec.name === "PushPull" || spec.name === "Copy" ||
    spec.options?.some(option => option.explicitOnly) === true;
  if (!isCompound) return undefined;
  if (INTERACTIVE_BARE_EXACT_COMMANDS.has(spec.name) && !/^\s*\S+\s/.test(text)) {
    return undefined;
  }
  return spec;
}

export function shouldSeparateExactArgumentDraft(
  ...args: Parameters<typeof resolveExactArgumentDraft>
): boolean {
  return Boolean(resolveExactArgumentDraft(...args));
}

export function exactArgumentDraftHint(
  ...args: Parameters<typeof resolveExactArgumentDraft>
): string | undefined {
  return /^\s*\S+\s/.test(args[0]) ? resolveExactArgumentDraft(...args)?.prompt : undefined;
}

function parseKeyValue(text: string): { key: string; value: string } | null {
  const match = text.trim().match(/^([A-Za-z][A-Za-z0-9_-]*)\s*=\s*(.*)$/);
  if (!match) return null;
  return { key: match[1] ?? "", value: match[2] ?? "" };
}

/* English-only command sanitizing lives in ../rhino/commandInputSanitize
   (shared with the macro paste/quote helpers; allows `;`, quotes, spaces). */

/** Bold the matched prefix of a command name inside the autocomplete list. */
function highlightedName(name: string, prefix: string): ReactNode {
  const p = prefix.trim();
  if (!p || !name.toLowerCase().startsWith(p.toLowerCase())) return name;
  return (
    <>
      <strong className="command-suggest-item__prefix">{name.slice(0, p.length)}</strong>
      {name.slice(p.length)}
    </>
  );
}

function logColor(kind: CommandLogEntry["kind"]): string {
  switch (kind) {
    case "command":
      return "var(--amber)";
    case "error":
      return "var(--red)";
    case "result":
      return "#8fe3a8";
    default:
      return "var(--text-1)";
  }
}

const iconBtnStyle: CSSProperties = {
  display: "inline-grid",
  placeItems: "center",
  width: 20,
  height: 20,
  flex: "none",
  borderRadius: 3,
  border: "1px solid transparent",
  background: "transparent",
  color: "var(--text-2)",
};

// A readonly text surface on Windows has selection and focus, but no IME
// edit context. Command keystrokes are applied explicitly instead of racing
// the browser's native composition buffer. Other platforms keep native input
// (including mobile soft keyboards and accessibility input).
const usesWindowsCommandKeys = () =>
  typeof navigator !== "undefined" &&
  (/^Win/i.test(navigator.platform) || /Windows NT/i.test(navigator.userAgent));

const EXACT_V2_CATALOG:RhinoCommandContext={authority:"exactV2"};

const INTERACTIVE_HINT =
  "Click in 3D viewport · Type value or x,y · Enter to confirm · Esc to cancel";

export default function CommandBar({
  language,
  measurementMode = false,
  historyDisclosure,
  exactAuthority = false,
  logs,
  activePrompt,
  lastCommand,
  disabled = false,
  focusRequest,
  onExecuteRaw,
  onUpdatePromptOption,
  onAcceptPrompt,
  onCancelPrompt,
  onRepeatLast,
  onClearLogs,
  onSubDTabToggle,
  customAliases,
  interactiveSession,
  onInteractiveText,
  onInteractiveOptionClick,
  onInteractiveCancel,
}: CommandBarProps) {
  const catalog=exactAuthority?EXACT_V2_CATALOG:undefined;
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const tr = (key: string, fallback?: string): string => t(lang, key, fallback);

  const [value, setValue] = useState("");
  const valueRef = useRef("");
  const completedRef = useRef<RhinoCommandSpec>();
  const setDraft = (next: string, completion?: RhinoCommandSpec) => {
    completedRef.current = completion;
    valueRef.current = next;
    setValue(next);
  };
  const [usage, setUsage] = useState(loadCommandUsage);
  const lastRecordedRef = useRef<string | null>(null);
  const windowsCommandKeys = usesWindowsCommandKeys();
  const [localExpanded, setExpanded] = useState(false);
  const expanded = historyDisclosure?.expanded ?? localExpanded;
  const [highlight, setHighlight] = useState(-1);
  const [dismissed, setDismissed] = useState(false);
  const composing = useRef(false);
  const [editingKey, setEditingKey] = useState<string | null>(null);
  const [editDraft, setEditDraft] = useState("");
  const [typedHistory, setTypedHistory] = useState<string[]>([]);
  const [historyIndex, setHistoryIndex] = useState<number | null>(null);

  const inputRef = useRef<HTMLInputElement | null>(null);
  const logRef = useRef<HTMLDivElement | null>(null);
  const lastFocusSeq = useRef<number | null>(null);
  const optionEditSettledRef = useRef(false);
  const twistChipOwnerRef = useRef<ActivePromptState | null>(null);
  const prevPromptRef = useRef<ActivePromptState | null>(null);
  const prevInteractiveRef = useRef<InteractiveSessionState | null>(null);
  const historyDraftRef = useRef("");
  const nextCaretRef = useRef<number | null>(null);

  useLayoutEffect(() => {
    const caret = nextCaretRef.current;
    nextCaretRef.current = null;
    if (caret !== null) inputRef.current?.setSelectionRange(caret, caret);
  }, [value]);

  const replaceCommandRange = (el: HTMLInputElement, start: number, end: number, text: string) => {
    const base = valueRef.current;
    const next = base.slice(0, start) + text + base.slice(end);
    const caret = start + text.length;
    if (next === base) {
      el.setSelectionRange(caret, caret);
    } else {
      nextCaretRef.current = caret;
      setDraft(next);
    }
    setHighlight(-1);
    setDismissed(false);
    setHistoryIndex(null);
  };

  // Global "type anywhere to command": focus and seed before the next key.
  useLayoutEffect(() => {
    if (!focusRequest || focusRequest.seq === lastFocusSeq.current) return;
    lastFocusSeq.current = focusRequest.seq;
    if (focusRequest.seedText !== undefined) {
      setDraft(sanitizeCommandInput(focusRequest.seedText));
      setHighlight(-1);
      setDismissed(false);
      setHistoryIndex(null);
    }
    const el = inputRef.current;
    if (!el) return;
    el.focus();
    if (focusRequest.seedText !== undefined) {
      const seed = sanitizeCommandInput(focusRequest.seedText);
      if (el.value === seed) el.setSelectionRange(seed.length, seed.length);
      else nextCaretRef.current = seed.length;
    }
  }, [focusRequest]);

  // A fresh prompt starts clean; the mouse-enabled ExtrudeSrf prompt
  // also owns its draft until the prompt closes.
  useLayoutEffect(() => {
    const previous = prevPromptRef.current;
    const closedSurfacePrompt = previous?.spec.name === "ExtrudeSrf" && activePrompt?.spec.name !== "ExtrudeSrf";
    if ((activePrompt && !previous) || closedSurfacePrompt) {
      setDraft("");
      setEditingKey(null);
      setHighlight(-1);
      setDismissed(false);
    }
    if (closedSurfacePrompt) {
      setHistoryIndex(null);
      historyDraftRef.current = "";
    }
    if (!activePrompt) setEditingKey(null);
    prevPromptRef.current = activePrompt;
  }, [activePrompt]);

  // A draft belongs to its 3D picker, including one finished by a
  // viewport click or Esc. Do not carry it into the next idle command.
  useLayoutEffect(() => {
    const prev = prevInteractiveRef.current;
    if (prev?.commandName !== interactiveSession?.commandName) {
      setDraft("");
      setHighlight(-1);
      setDismissed(false);
      setHistoryIndex(null);
      historyDraftRef.current = "";
    }
    prevInteractiveRef.current = interactiveSession ?? null;
  }, [interactiveSession]);

  // Train MRU command weights from toolbar/menu commands as well.
  useEffect(() => {
    if (!lastCommand || lastCommand === lastRecordedRef.current) return;
    lastRecordedRef.current = lastCommand;
    const head = lastCommand.trim().split(/\s+/)[0] ?? "";
    const canonical = findCommandSpec(head, customAliases, catalog)?.name;
    if (canonical) setUsage((prev) => recordCommandUsage(canonical, prev));
  }, [lastCommand, customAliases, catalog]);

  // Keep the Rhino command history pinned to its newest lines.
  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [logs, expanded]);

  const hasInteractive = Boolean(interactiveSession);
  const firstToken = value.trim().split(/\s+/)[0] ?? "";
  const computeSuggestions = (token: string): RhinoCommandSpec[] => {
    const base = (measurementMode ? suggestSketchupCommands : suggestRhinoCommands)(token, 16, customAliases, catalog);
    return rankSuggestedCommands(token, base, usage, customAliases, catalog).slice(0, 8);
  };
  const suggestions = useMemo<RhinoCommandSpec[]>(() => {
    if (activePrompt || hasInteractive) return [];
    const text = value.trim();
    if (!text || /\s/.test(text)) return [];
    // Macro input (`_Box; _SelAll`, `Box Width=10`) is submitted verbatim:
    // never let autocomplete hijack the first token.
    if (value.includes(";") || /\s/.test(value.trim())) return [];
    return computeSuggestions(firstToken);
  }, [activePrompt, hasInteractive, value, firstToken, customAliases, measurementMode, catalog, usage]);

  const showSuggestions =
    !dismissed && firstToken.length > 0 && suggestions.length > 0 && !/\s/.test(value.trim());
  useRhinoCommandCopy(showSuggestions || Boolean(activePrompt));
  const safeHighlight =
    highlight >= suggestions.length ? suggestions.length - 1 : highlight;

  // Inline ghost autocomplete: muted suffix of the top match (rec -> tangle).
  const ghostSuffix = useMemo(() => {
    if (hasInteractive || activePrompt || dismissed) return "";
    if (value.includes(";") || /\s/.test(value.trim())) return "";
    const text = value.trim();
    if (!text || /\s/.test(text) || text.length < 1) return "";
    const top = suggestions[0];
    if (!top) return "";
    if (!top.name.toLowerCase().startsWith(text.toLowerCase())) return "";
    if (top.name.length <= text.length) return "";
    return top.name.slice(text.length);
  }, [hasInteractive, activePrompt, dismissed, value, suggestions]);

  const run = (rawLine: string) => {
    const cmd = rawLine.trim();
    if (!cmd || disabled) return;
    const head = cmd.split(/\s+/)[0] ?? "";
    const canonical = findCommandSpec(head, customAliases, catalog)?.name;
    if (canonical) setUsage((prev) => recordCommandUsage(canonical, prev));
    setTypedHistory((h) => [cmd, ...h.filter((x) => x !== cmd)].slice(0, 50));
    setHistoryIndex(null);
    historyDraftRef.current = "";
    setDraft("");
    setHighlight(-1);
    setDismissed(false);
    setEditingKey(null);
    dispatchCommandLineWithFocus(cmd,()=>inputRef.current?.focus(),onExecuteRaw);
  };

  const runInvocation = (raw: string, ranked: readonly RhinoCommandSpec[], picked?: RhinoCommandSpec) => {
    run(resolveFastAutocompleteCommand(raw, ranked, customAliases, catalog, picked));
  };

  const submitInteractive = (raw: string) => {
    if (!onInteractiveText) return false;
    setTypedHistory((h) => (raw.trim() ? [raw.trim(), ...h.filter((x) => x !== raw.trim())].slice(0, 50) : h));
    setHistoryIndex(null);
    historyDraftRef.current = "";
    setDraft("");
    setHighlight(-1);
    setDismissed(false);
    onInteractiveText(raw);
    inputRef.current?.focus();
    return true;
  };

  const cancelInteractive = () => {
    if (onInteractiveCancel) onInteractiveCancel();
    else onCancelPrompt();
  };

  const submitCurrent = () => {
    if (disabled) return;
    // 3D interactive session takes precedence for the command-line text.
    if (interactiveSession && onInteractiveText) {
      dispatchInteractiveCommandDraft(valueRef.current, cancelInteractive, run, submitInteractive);
      return;
    }
    if (activePrompt) {
      const text = valueRef.current.trim();
      if (activePrompt.submitText || activePrompt.spec.name === "ExtrudeSrf") {
        setDraft("");
        void onAcceptPrompt(text);
        return;
      }
      if (!text) {
        void onAcceptPrompt();
        return;
      }
      const kv = parseKeyValue(text);
      if (kv && kv.key) {
        onUpdatePromptOption(kv.key, kv.value);
        setDraft("");
        return;
      }
      if (editingKey) {
        onUpdatePromptOption(editingKey, text);
        setEditingKey(null);
        setDraft("");
        return;
      }
      run(text);
      return;
    }

    const text = valueRef.current.trim();
    if (!text) {
      onRepeatLast();
      return;
    }
    const liveSuggestions = text === firstToken && showSuggestions
      ? suggestions
      : !dismissed && !/\s/.test(text) && !text.includes(";")
        ? computeSuggestions(text)
        : [];
    const picked = completedRef.current ??
      (showSuggestions && safeHighlight >= 0 && text === firstToken ? suggestions[safeHighlight] : undefined);
    runInvocation(text, dismissed ? [] : liveSuggestions, picked);
  };

  const pencilEscapeHeld=useRef(false);
  const handleEscape = () => {
    if (editingKey) {
      setEditingKey(null);
      return;
    }
    // The draft belongs to the cancelled step, not to the next idle Enter.
    // Test the old value first: a draft-only Esc must not cancel a pending pick.
    if (interactiveSession) {
      if (!valueRef.current.trim()) cancelInteractive();
    }
    else if (activePrompt || !valueRef.current.trim()) onCancelPrompt();
    setDraft("");
    setHighlight(-1);
    setDismissed(false);
    setHistoryIndex(null);
    historyDraftRef.current = "";
  };

  // Enter commits compound fields together. Do not change the existing
  // Space-to-submit gesture while a viewport tool owns command input.
  const compoundExtrudePrompt = !interactiveSession && activePrompt?.spec.name === "ExtrudeSrf";
  const compoundExactDraft = shouldSeparateExactArgumentDraft(value, catalog, customAliases, hasInteractive || !!activePrompt);
  const handleSpace = (e: React.KeyboardEvent<HTMLInputElement>) => {
    e.preventDefault();
    if (disabled) return;
    const current = valueRef.current;
    const caretPos =
      e.currentTarget?.selectionStart ?? inputRef.current?.selectionStart ?? current.length;
    if (
      compoundExtrudePrompt || compoundExactDraft || isExactJsonCommandDraft(current) || isInsideUnclosedQuote(current, caretPos ?? undefined) ||
      current.trimEnd().endsWith(";")
    ) {
      const el = e.currentTarget;
      const start = caretPos ?? current.length;
      replaceCommandRange(el, start, el.selectionEnd ?? start, " ");
      return;
    }
    if (interactiveSession) {
      const textStep = /^(Dot|Text|Leader)$/i.test(interactiveSession.commandName ?? "") && ((interactiveSession.pickedPoints?.length ?? 0) > 0 || Boolean(interactiveSession.editDotId));
      if (textStep && current.trim() !== "") {
        const el = e.currentTarget;
        const start = caretPos ?? current.length;
        replaceCommandRange(el, start, el.selectionEnd ?? start, " ");
        return;
      }
      if (current.trim() !== "") {
        if (onInteractiveText) submitCurrent();
        return;
      }
      if (interactiveSession.canFinishWithEnter || interactiveSession.sketchPencil) {
        if (onInteractiveText) submitInteractive("");
        else void onAcceptPrompt();
      }
      return;
    }
    submitCurrent();
  };

  // Rhino 9 Tab ergonomics: Tab on an empty idle command line toggles
  // SubD Smooth <-> Box without losing focus; Tab with text completes the
  // highlighted autocomplete suggestion. Tab never moves focus away.
  const handleTab = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (!valueRef.current.trim() && !activePrompt && !interactiveSession) {
      e.preventDefault();
      onSubDTabToggle?.();
      return;
    }
    e.preventDefault();
    if (valueRef.current.trim() && suggestions.length > 0) {
      const picked = suggestions[safeHighlight >= 0 ? safeHighlight : 0];
      if (picked) {
        setDraft(picked.name, picked);
        setHistoryIndex(null);
        setHighlight(-1);
        setDismissed(true);
        inputRef.current?.focus();
      }
    }
  };

  const onInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (disabled || (typeof document !== "undefined" && document.querySelector('dialog[open], [aria-modal="true"]:not([hidden])'))) return;
    const ime = isCommandImeKey(e.nativeEvent);
    // While a native editable input is composing, Enter/Space/Esc belong to
    // the IME. In the Windows English field those keys go to the CAD command.
    if (ime && !windowsCommandKeys) return;
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const key = ime ? e.code : e.key;

    if (windowsCommandKeys && (key === "Backspace" || key === "Delete")) {
      const el = e.currentTarget;
      // The global CAD binding owns an empty plain Delete/Backspace. The
      // Windows readonly workaround still edits any actual command draft.
      if (!ime && !e.shiftKey && isEmptyCommandDraft(el)) return;
      e.preventDefault();
      const start = el.selectionStart ?? valueRef.current.length;
      const end = el.selectionEnd ?? start;
      if (start !== end) replaceCommandRange(el, start, end, "");
      else if (key === "Backspace" && start > 0) replaceCommandRange(el, start - 1, end, "");
      else if (key === "Delete" && end < valueRef.current.length) replaceCommandRange(el, start, end + 1, "");
      return;
    }

    if (key === "Escape") {
      e.preventDefault();
      if (e.repeat && (pencilEscapeHeld.current || interactiveSession?.sketchPencil)) return;
      if (!e.repeat) pencilEscapeHeld.current=!!interactiveSession?.sketchPencil;
      handleEscape();
      return;
    }

    if (key === "ArrowDown" || key === "ArrowUp") {
      if (!hasInteractive && showSuggestions && suggestions.length > 0) {
        e.preventDefault();
        setHighlight((prev) => {
          if (key === "ArrowDown") return prev < 0 ? 0 : (prev + 1) % suggestions.length;
          return prev < 0 ? suggestions.length - 1 : (prev - 1 + suggestions.length) % suggestions.length;
        });
        return;
      }
      e.preventDefault();
      if (typedHistory.length === 0) return;
      if (key === "ArrowUp") {
        if (historyIndex === null) historyDraftRef.current = valueRef.current;
        const next = historyIndex === null ? 0 : Math.min(typedHistory.length - 1, historyIndex + 1);
        setHistoryIndex(next);
        setDraft(typedHistory[next] ?? "");
        setHighlight(-1);
        setDismissed(true);
      } else if (historyIndex !== null) {
        const next = historyIndex - 1;
        if (next < 0) {
          setHistoryIndex(null);
          setDraft(historyDraftRef.current);
        } else {
          setHistoryIndex(next);
          setDraft(typedHistory[next] ?? "");
        }
        setHighlight(-1);
        setDismissed(true);
      }
      return;
    }

    if (key === "Tab") {
      handleTab(e);
      return;
    }

    // Right-arrow / End accepts the inline ghost completion.
    if (
      (key === "ArrowRight" || key === "End") &&
      ghostSuffix &&
      !hasInteractive &&
      !activePrompt &&
      inputRef.current &&
      inputRef.current.selectionStart === valueRef.current.length &&
      inputRef.current.selectionEnd === valueRef.current.length
    ) {
      e.preventDefault();
      const top = suggestions[0];
      if (top) {
        setDraft(top.name, top);
        setHistoryIndex(null);
        setHighlight(-1);
        setDismissed(true);
      }
      return;
    }

    if (key === " " || key === "Spacebar" || e.code === "Space") {
      e.preventDefault();
      if (!e.repeat) handleSpace(e);
      return;
    }

    if (key === "Enter" || e.code === "NumpadEnter") {
      e.preventDefault();
      if (!e.repeat) submitCurrent();
      return;
    }

    if (windowsCommandKeys) {
      const el = e.currentTarget, start = el.selectionStart ?? valueRef.current.length;
      const text = commandPhysicalText(e.nativeEvent, valueRef.current.slice(0, start));
      if (text) {
        e.preventDefault();
        replaceCommandRange(el, start, el.selectionEnd ?? start, text);
      }
    }
  };

  const isRhinoTwistTextChip = (key: string) =>
    !interactiveSession && !measurementMode && activePrompt?.spec.name === "Twist" &&
    (key === "Angle" || key === "Center");

  const startEditOption = (key: string, current: string) => {
    optionEditSettledRef.current = false;
    twistChipOwnerRef.current = isRhinoTwistTextChip(key) ? activePrompt : null;
    setEditingKey(key);
    setEditDraft(current);
  };

  const commitEdit = (focusMain: boolean) => {
    if (!editingKey || optionEditSettledRef.current) return;
    // Focusing the main input can synchronously blur this option editor.
    optionEditSettledRef.current = true;
    const owner = twistChipOwnerRef.current;
    twistChipOwnerRef.current = null;
    if (owner) {
      // Hand the whole, immutable draft to the scoped parser. A changed
      // prompt/mode must not receive text from the previous chip editor.
      if (owner === activePrompt && isRhinoTwistTextChip(editingKey)) {
        onUpdatePromptOption(editingKey, editDraft);
      }
    } else {
      const next = editDraft.trim();
      if (next !== "") onUpdatePromptOption(editingKey, next);
    }
    setEditingKey(null);
    if (focusMain) inputRef.current?.focus();
  };

  const cancelEdit = () => {
    optionEditSettledRef.current = true;
    twistChipOwnerRef.current = null;
    setEditingKey(null);
    inputRef.current?.focus();
  };

  const handleInteractiveOptionClick = (key: string, current: string) => {
    if (disabled) return;
    const trimmed = current.trim();
    const isFiniteNumeric = trimmed !== "" && Number.isFinite(Number(trimmed));
    if (!isFiniteNumeric && onInteractiveOptionClick) {
      onInteractiveOptionClick(key);
      inputRef.current?.focus();
      return;
    }
    const lower = current.trim().toLowerCase();
    if (lower === "yes" || lower === "no" || lower === "true" || lower === "false") {
      const next = lower === "yes" || lower === "true" ? "No" : "Yes";
      if (onInteractiveText) {
        submitInteractive(`${key}=${next}`);
        return;
      }
    }
    // Numeric / free-form option: seed the command line for editing.
    setDraft(`${key}=`);
    setHighlight(-1);
    setDismissed(false);
    inputRef.current?.focus();
    try {
      inputRef.current?.setSelectionRange(`${key}=`.length, `${key}=`.length);
    } catch {
      // Selection may be unavailable in some embeddings; focus is enough.
    }
  };

  // Rhino 9 console: compact 2-line default history, expandable to 6 lines.
  const visibleLogs = logs.slice(expanded ? -6 : -2);
  const interactiveOptions = interactiveSession
    ? Object.entries(interactiveSession.options).filter(
        ([key], _, entries) => key !== "__selecting" && !(key === "NumSides" && entries.some(([k]) => k === "Sides")),
      )
    : [];
  const canCloseInteractive =
    interactiveSession != null &&
    (interactiveSession.commandName === "Polyline" || interactiveSession.commandName === "InterpCrv") &&
    interactiveSession.pickedPoints.length >= 3;

  /* Inline prompt: the prompt text replaces the idle `Command:` label inside
     the one fixed-height row, so mounting a prompt never moves the bar. */
  const promptActive = Boolean(interactiveSession || activePrompt);
  const rawDraftHint = exactArgumentDraftHint(value, catalog, customAliases, promptActive);
  const draftHint = rawDraftHint === undefined ? undefined : localizeCommandText(lang, rawDraftHint);
  const draftHintId = useId();
  const rawPromptLabel = interactiveSession
    ? pencilSurfacePrompt(interactiveSession,lang==="zh-CN")
    : activePrompt
      ? activePrompt.spec.prompt
      : "";
  const promptLabel = localizeCommandText(lang, rawPromptLabel);
  const promptCommandName = interactiveSession
    ? interactiveSession.commandName
    : activePrompt
      ? activePrompt.spec.name
      : "";

  return (
    <div className={measurementMode ? "command-bar command-bar--measurement" : "command-bar"}>
      {/* Rhino command history — 2 lines, expandable to 6 */}
      <div
        ref={logRef}
        className={`command-bar__history${expanded ? " is-expanded" : ""}`}
        aria-label={tr("command.historyAria", "Command history")}
        style={
          expanded
            ? { height: 96, overflowY: "auto", padding: "3px 8px" }
            : { height: "var(--rhino9-command-history, 36px)", overflowY: "auto", padding: "var(--rhino9-command-history-pad, 3px) 8px" }
        }
      >
        {visibleLogs.length === 0 ? (
          <div className="command-bar__history-empty">
            {tr("command.historyEmpty", "No commands yet — type below, or press Enter/Space on an empty line to repeat the last command.")}
          </div>
        ) : (
          visibleLogs.map((entry) => (
            <div
              key={entry.id}
              className={`command-bar__log-line command-bar__log-line--${entry.kind} is-${entry.kind}`}
              style={{ color: logColor(entry.kind) }}
            >
              <span className="command-bar__log-time">{entry.time}</span>
              <span className="command-bar__log-text">
                {entry.kind === "command" ? entry.text : localizeCommandText(lang, entry.text)}
                {entry.warnings && entry.warnings.length > 1 && (
                  <ImportWarnings warnings={entry.warnings} zh={lang === "zh-CN"} />
                )}
              </span>
            </div>
          ))
        )}
      </div>

      {/* Single fixed-height row. A live prompt is rendered INLINE in the
          Command: label slot so the bar never grows or jumps by a pixel. */}
      <div className={`command-bar__row${promptActive ? " is-prompt" : showSuggestions ? " is-suggesting" : ""}`}>
        {measurementMode && <span className="command-bar__measurement-label">{lang === "zh-CN" ? "测量 / 命令" : "Measurements / Command"}</span>}
        {promptActive ? (
          <div
            className="command-bar__prompt-inline"
            title={
              interactiveSession
                ? tr("command.interactiveHint", INTERACTIVE_HINT)
                : activePrompt
                  ? formatCommandOptions(activePrompt.spec, activePrompt.values)
                  : undefined
            }
          >
            <span className="command-bar__prompt-text">{promptLabel}</span>
            <span
              className="command-bar__options"
              aria-label={
                interactiveSession
                  ? tr("command.optionsAria", "Interactive command options")
                  : tr("command.legacyOptionsAria", "Command options")
              }
            >
              <span className="command-bar__options-name">{promptCommandName}:</span>
              <span className="command-bar__paren">(</span>
              {interactiveSession
                ? [
                    ...(interactiveSession.exactPencilReset&&!interactiveSession.pencilInstance?["SlopeSplit","Direction","Ring","Project","OnSurface","SplitFace"].map((key,i)=>(
                      <button key={key} type="button" className="command-option-pill" disabled={disabled} aria-pressed={interactiveSession.pencilSurfaceMode===key.toLowerCase()} title={key}
                        onClick={e=>{e.currentTarget.blur();submitInteractive(key);}}>
                        {lang==="zh-CN"?["斜投分面","定向投影","\u73af\u5207","\u6295\u5f71","\u8d34\u9762","\u5206\u9762"][i]:key}
                      </button>)):[]),
                    ...interactiveOptions.map(([key, current]) => (
                      <button
                        key={key}
                        type="button"
                        className="command-option-pill"
                        disabled={disabled}
                        title={`${tr("command.set", "Set")} ${commandOptionLabel(lang,key)}`}
                        onClick={(e) => {
                          e.currentTarget.blur();
                          handleInteractiveOptionClick(key, current);
                        }}
                      >
                        <span className="command-option-pill__key">{commandOptionLabel(lang,key)}=</span>
                        <span className="command-option-pill__value">{current}</span>
                      </button>
                    )),
                    canCloseInteractive ? (
                      <button
                        key="__close"
                        type="button"
                        className="command-option-pill"
                        disabled={disabled}
                        title={tr("command.closeTitle", "Close curve and finish (Close)")}
                        onClick={(e) => {
                          e.currentTarget.blur();
                          if (onInteractiveText) submitInteractive("close");
                        }}
                      >
                        {tr("command.close", "Close")}
                      </button>
                    ) : null,
                    interactiveSession.pickedPoints.length > 0 ? (
                      <button
                        key="__undo"
                        type="button"
                        className="command-option-pill"
                        disabled={disabled}
                        title={tr("command.undoTitle", "Undo last picked point (Undo)")}
                        onClick={(e) => {
                          e.currentTarget.blur();
                          if (onInteractiveText) submitInteractive("u");
                        }}
                      >
                        {tr("command.undo", "Undo")}
                      </button>
                    ) : null,
                  ]
                : (activePrompt?.spec.options ?? []).map((option) => {
                    const current = activePrompt?.values[option.key] ?? option.defaultValue;
                    if (editingKey === option.key) {
                      return (
                        <span key={option.key} className="command-option-edit">
                          <span style={{ color: "var(--text-1)" }}>{commandOptionLabel(lang,option.key)}=</span>
                          <input
                            autoFocus
                            className="command-option-edit__input"
                            value={editDraft}
                            disabled={disabled}
                            spellCheck={false}
                            autoComplete="off"
                            aria-label={`${tr("command.edit", "Edit")} ${commandOptionLabel(lang,option.key)}`}
                            onChange={(e) => {
                              const draft = e.currentTarget.value;
                              setEditDraft(twistChipOwnerRef.current ? draft : sanitizeCommandInput(draft));
                            }}
                            onKeyDown={(e) => {
                              if (e.nativeEvent.isComposing || e.keyCode === 229) return;
                              if (e.key === "Enter") {
                                e.preventDefault();
                                e.stopPropagation();
                                commitEdit(true);
                              } else if (e.key === "Escape") {
                                e.preventDefault();
                                e.stopPropagation();
                                cancelEdit();
                              }
                            }}
                            onBlur={() => commitEdit(false)}
                            style={{ width: `${Math.max(5, editDraft.length + 2)}ch` }}
                          />
                        </span>
                      );
                    }
                    return (
                      <button
                        key={option.key}
                        type="button"
                        className="command-option-pill"
                        disabled={disabled}
                        title={`${tr("command.set", "Set")} ${commandOptionLabel(lang,option.key)} (${option.kind})`}
                        onClick={(e) => {
                          e.currentTarget.blur();
                          startEditOption(option.key, current);
                        }}
                      >
                        <span className="command-option-pill__key">{commandOptionLabel(lang,option.key)}=</span>
                        <span className="command-option-pill__value">{current}</span>
                      </button>
                    );
                  })}
              <span className="command-bar__paren">)</span>
            </span>
            <span className="command-bar__prompt-actions">
              <button
                type="button"
                className="command-prompt-btn command-prompt-btn--accept"
                disabled={disabled}
                title={
                  interactiveSession || compoundExtrudePrompt
                    ? tr("command.finishTitle", "Finish (Enter)")
                    : tr("command.acceptTitle", "Accept (Enter/Space on empty line)")
                }
                onClick={(e) => {
                  e.currentTarget.blur();
                  if (interactiveSession) {
                    if (!submitInteractive("")) void onAcceptPrompt();
                  } else if (activePrompt?.submitText || activePrompt?.spec.name === "ExtrudeSrf") {
                    submitCurrent();
                  } else {
                    void onAcceptPrompt();
                  }
                }}
                style={iconBtnStyle}
              >
                <Check size={14} />
              </button>
              <button
                type="button"
                className="command-prompt-btn command-prompt-btn--cancel"
                disabled={disabled}
                title={tr("command.cancelTitle", "Cancel (Esc)")}
                onClick={(e) => {
                  e.currentTarget.blur();
                  if (interactiveSession) cancelInteractive();
                  else onCancelPrompt();
                }}
                style={iconBtnStyle}
              >
                <X size={14} />
              </button>
            </span>
          </div>
        ) : draftHint ? (
          <span className="command-bar__prompt-inline" title={draftHint}>
            <span className="command-bar__prompt-text" id={draftHintId}>{draftHint}</span>
          </span>
        ) : !measurementMode ? (
          <span className="command-bar__prompt">
            <Terminal size={13} /> {tr("command.label", "Command:")}
          </span>
        ) : null}
        <div className="command-bar__input-wrap">
          {ghostSuffix && (
            <div
              aria-hidden="true"
              className="command-bar__ghost"
              style={{
                position: "absolute",
                inset: 0,
                display: "flex",
                alignItems: "center",
                padding: "0 8px",
                pointerEvents: "none",
                fontFamily: "var(--mono)",
                fontSize: 12,
                whiteSpace: "pre",
                overflow: "hidden",
              }}
            >
              <span style={{ visibility: "hidden" }}>{value}</span>
              <span style={{ color: "var(--text-3)", opacity: 0.75 }}>{ghostSuffix}</span>
            </div>
          )}
          <input
            ref={inputRef}
            className="command-bar__input"
            aria-describedby={draftHint ? draftHintId : undefined}
            value={value}
            disabled={disabled}
            readOnly={windowsCommandKeys}
            // Tab and history recall intentionally close the list. A fresh
            // visit to the same draft must not require retyping a character.
            onFocus={() => { if (!composing.current) setDismissed(false); }}
            onBlur={() => { composing.current = false; }}
            onClick={() => { if (!composing.current) setDismissed(false); }}
            onCompositionStart={() => { composing.current = !windowsCommandKeys; }}
            onChange={(e) => {
              if (windowsCommandKeys) return;
              // A controlled input must echo the live draft or React restores
              // the previous value and Chromium drops the composition range.
              if ((e.nativeEvent as InputEvent).isComposing) {
                setDraft(e.currentTarget.value);
                setDismissed(true);
                return;
              }
              setDraft(sanitizeCommandLine(e.target.value));
              setHighlight(-1);
              setDismissed(false);
              setHistoryIndex(null);
            }}
            onCompositionEnd={(e) => {
              composing.current = false;
              if (windowsCommandKeys) return;
              setDraft(sanitizeCommandLine(e.currentTarget.value));
              setHighlight(-1);
              setDismissed(false);
              setHistoryIndex(null);
            }}
            onPaste={(e) => {
              const pasted = e.clipboardData.getData("text/plain");
              if (!windowsCommandKeys && !/[\r\n]/.test(pasted)) return;
              if (!pasted) return;
              e.preventDefault();
              const el = e.currentTarget;
              const start = el.selectionStart ?? valueRef.current.length;
              const prefix = valueRef.current.slice(0, start);
              const normalized = /[\r\n]/.test(pasted)
                ? normalizePastedCommandText(pasted, prefix)
                : sanitizeCommandLine(pasted, prefix);
              if (normalized) replaceCommandRange(el, start, el.selectionEnd ?? start, normalized);
            }}
            onCut={(e) => {
              if (!windowsCommandKeys) return;
              const el = e.currentTarget;
              const start = el.selectionStart ?? 0;
              const end = el.selectionEnd ?? start;
              if (start === end) return;
              e.preventDefault();
              e.clipboardData.setData("text/plain", valueRef.current.slice(start, end));
              replaceCommandRange(el, start, end, "");
            }}
            onKeyDown={onInputKeyDown}
            placeholder={
              interactiveSession
                ? tr("command.placeholder.interactive", "Type value, x,y or Key=Value — Enter to confirm, Esc to cancel…")
                : compoundExtrudePrompt
                  ? lang === "zh-CN" ? "例如 Height=2m Direction=1,1,1；Enter 确认，Esc 取消…" : "Example: Height=2m Direction=1,1,1 · Enter to confirm, Esc to cancel…"
                  : activePrompt
                    ? tr("command.placeholder.prompt", "Type Key=Value, or press Enter/Space to accept, Esc to cancel…")
                    : measurementMode ? (lang === "zh-CN" ? "输入命令…" : "Type a command…") : tr("command.placeholder.normal", "Type a command — Box, ZE, Move 10,0,5… (Enter/Space on empty repeats)")
            }
            aria-label={measurementMode ? (lang === "zh-CN" ? "测量与命令输入" : "Measurements and command input") : tr("command.inputAria", "Rhino command input")}
            spellCheck={false}
            autoComplete="off"
            style={{
              paddingRight: 36,
              ...(ghostSuffix ? { background: "transparent", position: "relative", zIndex: 1 } : {}),
            }}
          />
          <span
            className="command-bar__en-badge"
            aria-hidden="true"
            title={compoundExtrudePrompt
              ? lang === "zh-CN" ? "空格分隔参数，Enter 确认拉伸" : "Space separates fields; Enter confirms extrusion."
              : compoundExactDraft
                ? lang === "zh-CN" ? "空格分隔参数，Enter 确认" : "Space separates fields; Enter confirms the command."
                : tr("command.enBadgeTitle", "English-only command input — Space/Enter confirms, never inserts a space")}
            style={{
              position: "absolute",
              right: 8,
              top: "50%",
              transform: "translateY(-50%)",
              zIndex: 2,
              fontSize: 9,
              fontWeight: 700,
              letterSpacing: "0.08em",
              lineHeight: 1.4,
              padding: "1px 4px",
              borderRadius: 2,
              border: "1px solid rgba(255,255,255,0.18)",
              color: "var(--text-3)",
              background: "rgba(0,0,0,0.25)",
              pointerEvents: "none",
            }}
          >
            EN
          </span>
          {showSuggestions && (
            <div role="listbox" aria-label={tr("command.suggestionsAria", "Command suggestions")} className="command-bar__suggestions">
              {suggestions.map((spec, i) => (
                <button
                  key={spec.name}
                  type="button"
                  role="option"
                  aria-selected={i === safeHighlight}
                  className={`command-suggest-item${i === safeHighlight ? " is-highlighted" : ""}`}
                  disabled={disabled}
                  onMouseDown={(e) => {
                    e.preventDefault();
                  }}
                  onClick={() => runInvocation(spec.name, [], spec)}
                >
                  <span className="command-suggest-item__name">
                    {highlightedName(spec.name, firstToken)}
                  </span>
                  {spec.aliases.length > 0 && (
                    <span className="command-suggest-item__aliases">
                      [{spec.aliases.join("] [")}]
                    </span>
                  )}
                  <span className="command-suggest-item__summary" title={commandSummary(lang,spec)}>
                    {commandSummary(lang,spec)}
                  </span>
                  {spec.shortcut && (
                    <span className="command-suggest-item__shortcut">{spec.shortcut}</span>
                  )}
                  <span className="command-suggest-item__category">{spec.category}</span>
                </button>
              ))}
            </div>
          )}
        </div>

        <button
          type="button"
          className="command-bar__repeat"
          disabled={disabled || !lastCommand}
          onClick={(e) => { e.currentTarget.blur(); onRepeatLast(); }}
          title={lastCommand ? `${tr("command.repeatTitlePrefix", "Repeat")} ${lastCommand} (Enter/Space)` : tr("command.noPrevious", "No previous command")}
        >
          <History size={12} />
          {tr("command.last", "Last:")} {lastCommand ?? "—"}
        </button>

        <button
          type="button"
          className="command-bar__icon-btn command-bar__expand-btn"
          aria-expanded={expanded}
          title={expanded ? tr("command.showFewerLines", "Show fewer history lines (2)") : tr("command.showMoreLines", "Show more history lines (6)")}
          onClick={(e) => { e.currentTarget.blur(); (historyDisclosure?.toggle ?? (() => setExpanded(v => !v)))(); }}
          style={iconBtnStyle}
        >
          {expanded ? <ChevronDown size={15} /> : <ChevronUp size={15} />}
        </button>
        <button
          type="button"
          className="command-bar__icon-btn command-bar__clear-btn"
          disabled={disabled || !onClearLogs || logs.length === 0}
          title={tr("command.clearTitle", "Clear command history")}
          onClick={(e) => { e.currentTarget.blur(); onClearLogs?.(); }}
          style={iconBtnStyle}
        >
          <Trash2 size={14} />
        </button>
      </div>
    </div>
  );
}
