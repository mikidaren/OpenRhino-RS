import { useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import { Check, ChevronDown, ChevronUp, History, Terminal, Trash2, X } from "lucide-react";
import type { CommandLogEntry, InteractiveSessionState } from "../types/blueprint";
import {
  findCommandSpec,
  formatCommandOptions,
  suggestCommands,
} from "../rhino/commands";
import type { RhinoCommandSpec } from "../rhino/commands";

export interface ActivePromptState {
  spec: RhinoCommandSpec;
  values: Record<string, string>;
}

export interface CommandBarProps {
  logs: CommandLogEntry[];
  activePrompt: ActivePromptState | null;
  lastCommand: string | null;
  disabled?: boolean;
  focusRequest?: { seq: number; seedText?: string };
  onExecuteRaw: (raw: string) => void | Promise<void>;
  onUpdatePromptOption: (key: string, value: string) => void;
  onAcceptPrompt: () => void | Promise<void>;
  onCancelPrompt: () => void;
  onRepeatLast: () => void;
  onClearLogs?: () => void;
  interactiveSession?: InteractiveSessionState | null;
  onInteractiveText?: (raw: string) => void;
  onInteractiveOptionClick?: (key: string) => void;
  onInteractiveCancel?: () => void;
}

function parseKeyValue(text: string): { key: string; value: string } | null {
  const match = text.trim().match(/^([A-Za-z][A-Za-z0-9_-]*)\s*=\s*(.*)$/);
  if (!match) return null;
  return { key: match[1] ?? "", value: match[2] ?? "" };
}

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
  width: 24,
  height: 24,
  flex: "none",
  borderRadius: 6,
  border: "1px solid transparent",
  background: "transparent",
  color: "var(--text-2)",
};

const INTERACTIVE_HINT =
  "Click in 3D viewport · Type value or x,y · RMB/Enter finish · Esc cancel";

export default function CommandBar({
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
  interactiveSession,
  onInteractiveText,
  onInteractiveOptionClick,
  onInteractiveCancel,
}: CommandBarProps) {
  const [value, setValue] = useState("");
  const [expanded, setExpanded] = useState(false);
  const [highlight, setHighlight] = useState(-1);
  const [dismissed, setDismissed] = useState(false);
  const [editingKey, setEditingKey] = useState<string | null>(null);
  const [editDraft, setEditDraft] = useState("");
  const [typedHistory, setTypedHistory] = useState<string[]>([]);
  const [historyIndex, setHistoryIndex] = useState<number | null>(null);

  const inputRef = useRef<HTMLInputElement | null>(null);
  const logRef = useRef<HTMLDivElement | null>(null);
  const lastFocusSeq = useRef<number | null>(null);
  const cancelEditRef = useRef(false);
  const prevPromptRef = useRef<ActivePromptState | null>(null);
  const prevInteractiveRef = useRef<InteractiveSessionState | null>(null);

  // Global "type anywhere to command": focus immediately and seed keystrokes.
  useEffect(() => {
    if (!focusRequest || focusRequest.seq === lastFocusSeq.current) return;
    lastFocusSeq.current = focusRequest.seq;
    if (focusRequest.seedText !== undefined) {
      setValue(focusRequest.seedText);
      setHighlight(-1);
      setDismissed(false);
      setHistoryIndex(null);
    }
    const el = inputRef.current;
    if (!el) return;
    el.focus();
    if (focusRequest.seedText !== undefined) {
      try {
        el.setSelectionRange(el.value.length, el.value.length);
      } catch {
        // Seeded text may not support selection in every embedding; focus is enough.
      }
    }
  }, [focusRequest]);

  // A fresh interactive prompt starts from a clean command line.
  useEffect(() => {
    if (activePrompt && !prevPromptRef.current) {
      setValue("");
      setEditingKey(null);
      setHighlight(-1);
      setDismissed(false);
    }
    if (!activePrompt) setEditingKey(null);
    prevPromptRef.current = activePrompt;
  }, [activePrompt]);

  // A fresh 3D interactive session (new object identity with a new command
  // name) also starts from a clean line; step changes keep typed text.
  useEffect(() => {
    const prev = prevInteractiveRef.current;
    if (
      interactiveSession &&
      (!prev || prev.commandName !== interactiveSession.commandName)
    ) {
      setValue("");
      setHighlight(-1);
      setDismissed(false);
      setHistoryIndex(null);
    }
    prevInteractiveRef.current = interactiveSession ?? null;
  }, [interactiveSession]);

  // Keep the Rhino command history pinned to its newest lines.
  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [logs, expanded]);

  const hasInteractive = Boolean(interactiveSession);
  const firstToken = value.trim().split(/\s+/)[0] ?? "";
  const suggestions = useMemo< RhinoCommandSpec[]>(() => {
    if (activePrompt || hasInteractive) return [];
    const text = value.trim();
    if (!text || /\s/.test(text)) return [];
    return suggestCommands(firstToken, 8);
  }, [activePrompt, hasInteractive, value, firstToken]);

  const showSuggestions =
    !dismissed && firstToken.length > 0 && suggestions.length > 0 && !/\s/.test(value.trim());
  const safeHighlight =
    highlight >= suggestions.length ? suggestions.length - 1 : highlight;

  // Inline ghost autocomplete: muted suffix of the top match (rec -> tangle).
  const ghostSuffix = useMemo(() => {
    if (hasInteractive || activePrompt || dismissed) return "";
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
    setTypedHistory((h) => [cmd, ...h.filter((x) => x !== cmd)].slice(0, 50));
    setHistoryIndex(null);
    setValue("");
    setHighlight(-1);
    setDismissed(false);
    setEditingKey(null);
    void onExecuteRaw(cmd);
    inputRef.current?.focus();
  };

  const submitInteractive = (raw: string) => {
    if (!onInteractiveText) return false;
    setTypedHistory((h) => (raw.trim() ? [raw.trim(), ...h.filter((x) => x !== raw.trim())].slice(0, 50) : h));
    setHistoryIndex(null);
    setValue("");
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
      submitInteractive(value);
      return;
    }
    if (activePrompt) {
      const text = value.trim();
      if (!text) {
        void onAcceptPrompt();
        return;
      }
      const kv = parseKeyValue(text);
      if (kv && kv.key) {
        onUpdatePromptOption(kv.key, kv.value);
        setValue("");
        return;
      }
      if (editingKey) {
        onUpdatePromptOption(editingKey, text);
        setEditingKey(null);
        setValue("");
        return;
      }
      run(text);
      return;
    }

    const text = value.trim();
    if (!text) {
      onRepeatLast();
      return;
    }
    if (showSuggestions) {
      const picked = suggestions[safeHighlight >= 0 ? safeHighlight : 0];
      if (picked) {
        run(picked.name);
        return;
      }
    }
    run(text);
  };

  const handleSpace = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (disabled) return;
    if (interactiveSession && onInteractiveText) {
      const text = value.trim();
      if (text === "") {
        e.preventDefault();
        submitInteractive("");
        return;
      }
      // Rhino Space acts as Enter after a complete option word; otherwise
      // the space is value input (e.g. `20 15` width/depth entry).
      if (/^(close|undo|u|c|center)$/i.test(text)) {
        e.preventDefault();
        submitInteractive(text);
      }
      return;
    }
    if (activePrompt) {
      if (value.trim() === "") {
        e.preventDefault();
        void onAcceptPrompt();
        return;
      }
      const kv = parseKeyValue(value);
      if (kv && kv.key) {
        e.preventDefault();
        onUpdatePromptOption(kv.key, kv.value);
        setValue("");
      }
      return;
    }
    if (value.trim() === "") {
      e.preventDefault();
      onRepeatLast();
      return;
    }
    if (/\s/.test(value.trim())) return; // typing arguments — let the space in
    if (showSuggestions && safeHighlight >= 0) {
      const picked = suggestions[safeHighlight];
      if (picked) {
        e.preventDefault();
        run(picked.name);
        return;
      }
    }
    const spec = findCommandSpec(value.trim());
    if (spec) {
      e.preventDefault();
      run(spec.name);
      return;
    }
    // Ghost autocomplete: Space executes the #1 highlighted match.
    if (ghostSuffix) {
      const top = suggestions[0];
      if (top) {
        e.preventDefault();
        run(top.name);
      }
    }
  };

  const onInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (disabled) return;

    if (e.key === "Escape") {
      e.preventDefault();
      if (editingKey) {
        setEditingKey(null);
      } else if (interactiveSession) {
        cancelInteractive();
      } else if (activePrompt) {
        onCancelPrompt();
      } else if (showSuggestions) {
        setDismissed(true);
        setHighlight(-1);
      } else {
        setValue("");
      }
      return;
    }

    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      if (!hasInteractive && showSuggestions && suggestions.length > 0) {
        e.preventDefault();
        setHighlight((prev) => {
          if (e.key === "ArrowDown") return prev < 0 ? 0 : (prev + 1) % suggestions.length;
          return prev < 0 ? suggestions.length - 1 : (prev - 1 + suggestions.length) % suggestions.length;
        });
        return;
      }
      e.preventDefault();
      if (typedHistory.length === 0) return;
      if (e.key === "ArrowUp") {
        const next = historyIndex === null ? 0 : Math.min(typedHistory.length - 1, historyIndex + 1);
        setHistoryIndex(next);
        setValue(typedHistory[next] ?? "");
      } else if (historyIndex !== null) {
        const next = historyIndex - 1;
        if (next < 0) {
          setHistoryIndex(null);
          setValue("");
        } else {
          setHistoryIndex(next);
          setValue(typedHistory[next] ?? "");
        }
      }
      return;
    }

    if (e.key === "Tab" && showSuggestions) {
      e.preventDefault();
      const picked = suggestions[safeHighlight >= 0 ? safeHighlight : 0];
      if (picked) {
        setValue(picked.name);
        setHighlight(-1);
        setDismissed(true);
        inputRef.current?.focus();
      }
      return;
    }

    // Right-arrow / End accepts the inline ghost completion.
    if (
      (e.key === "ArrowRight" || e.key === "End") &&
      ghostSuffix &&
      !hasInteractive &&
      !activePrompt &&
      inputRef.current &&
      inputRef.current.selectionStart === value.length &&
      inputRef.current.selectionEnd === value.length
    ) {
      e.preventDefault();
      const top = suggestions[0];
      if (top) setValue(top.name);
      return;
    }

    if (e.key === " " || e.key === "Spacebar") {
      handleSpace(e);
      return;
    }

    if (e.key === "Enter") {
      e.preventDefault();
      submitCurrent();
    }
  };

  const startEditOption = (key: string, current: string) => {
    cancelEditRef.current = false;
    setEditingKey(key);
    setEditDraft(current);
  };

  const commitEdit = (focusMain: boolean) => {
    if (!editingKey || cancelEditRef.current) return;
    const next = editDraft.trim();
    if (next !== "") onUpdatePromptOption(editingKey, next);
    setEditingKey(null);
    if (focusMain) inputRef.current?.focus();
  };

  const cancelEdit = () => {
    cancelEditRef.current = true;
    setEditingKey(null);
    inputRef.current?.focus();
  };

  const handleInteractiveOptionClick = (key: string, current: string) => {
    if (disabled) return;
    if (onInteractiveOptionClick) {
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
    setValue(`${key}=`);
    setHighlight(-1);
    setDismissed(false);
    inputRef.current?.focus();
    try {
      inputRef.current?.setSelectionRange(`${key}=`.length, `${key}=`.length);
    } catch {
      // Selection may be unavailable in some embeddings; focus is enough.
    }
  };

  // Sleek 2-line default history, expandable to 6 lines.
  const visibleLogs = logs.slice(expanded ? -6 : -2);
  const interactiveOptions = interactiveSession ? Object.entries(interactiveSession.options) : [];
  const canCloseInteractive =
    interactiveSession != null &&
    (interactiveSession.commandName === "Polyline" || interactiveSession.commandName === "InterpCrv") &&
    interactiveSession.pickedPoints.length >= 3;

  return (
    <div className="command-bar">
      {/* Rhino command history — 2 lines, expandable to 6 */}
      <div
        ref={logRef}
        className={`command-bar__history${expanded ? " is-expanded" : ""}`}
        aria-label="Command history"
        style={
          expanded
            ? { height: 132, overflowY: "auto", padding: "5px 12px" }
            : { height: 48, overflowY: "auto", padding: "5px 12px" }
        }
      >
        {visibleLogs.length === 0 ? (
          <div className="command-bar__history-empty">
            No commands yet — type below, or press Enter/Space on an empty line to repeat the last command.
          </div>
        ) : (
          visibleLogs.map((entry) => (
            <div
              key={entry.id}
              className={`command-bar__log-line command-bar__log-line--${entry.kind} is-${entry.kind}`}
              style={{ color: logColor(entry.kind) }}
            >
              <span className="command-bar__log-time">{entry.time}</span>
              <span className="command-bar__log-text">{entry.text}</span>
            </div>
          ))
        )}
      </div>

      {/* Rhino 3D interactive prompt: prompt + clickable options + hint */}
      {interactiveSession && (
        <div className="command-bar__prompt-options" style={{ padding: "1px 12px 3px" }}>
          <div
            style={{
              display: "flex",
              alignItems: "baseline",
              gap: 10,
              flexWrap: "wrap",
            }}
          >
            <span
              className="command-bar__prompt-text"
              style={{ color: "var(--text-0)", fontWeight: 700, fontSize: 12.5 }}
            >
              {interactiveSession.prompt}
            </span>
            <span
              style={{
                marginLeft: "auto",
                fontFamily: "var(--mono)",
                fontSize: 10.5,
                color: "var(--text-3)",
                whiteSpace: "nowrap",
              }}
            >
              {INTERACTIVE_HINT}
            </span>
          </div>
          <div className="command-bar__options" aria-label="Interactive command options">
            <span className="command-bar__options-name">{interactiveSession.commandName}:</span>
            <span className="command-bar__paren">(</span>
            {interactiveOptions.map(([key, current]) => (
              <button
                key={key}
                type="button"
                className="command-option-pill"
                disabled={disabled}
                title={`Set ${key}`}
                onClick={() => handleInteractiveOptionClick(key, current)}
              >
                <span className="command-option-pill__key">{key}=</span>
                <span className="command-option-pill__value">{current}</span>
              </button>
            ))}
            {canCloseInteractive && (
              <button
                type="button"
                className="command-option-pill"
                disabled={disabled}
                title="Close curve and finish (Close)"
                onClick={() => {
                  if (onInteractiveText) submitInteractive("close");
                }}
              >
                Close
              </button>
            )}
            {interactiveSession.pickedPoints.length > 0 && (
              <button
                type="button"
                className="command-option-pill"
                disabled={disabled}
                title="Undo last picked point (Undo)"
                onClick={() => {
                  if (onInteractiveText) submitInteractive("u");
                }}
              >
                Undo
              </button>
            )}
            <span className="command-bar__paren">)</span>
            {interactiveSession.canFinishWithEnter && (
              <button
                type="button"
                className="command-prompt-btn command-prompt-btn--accept"
                disabled={disabled}
                title="Finish (Enter/RMB)"
                onClick={() => {
                  if (!submitInteractive("")) void onAcceptPrompt();
                }}
                style={iconBtnStyle}
              >
                <Check size={14} />
              </button>
            )}
            <button
              type="button"
              className="command-prompt-btn command-prompt-btn--cancel"
              disabled={disabled}
              title="Cancel (Esc)"
              onClick={cancelInteractive}
              style={iconBtnStyle}
            >
              <X size={14} />
            </button>
          </div>
        </div>
      )}

      {/* Legacy active prompt: Rhino's clickable ( Key=Value … ) options bar */}
      {activePrompt && !interactiveSession && (
        <div className="command-bar__prompt-options">
          <div className="command-bar__prompt-text">{activePrompt.spec.prompt}</div>
          <div
            className="command-bar__options"
            aria-label="Command options"
            title={formatCommandOptions(activePrompt.spec, activePrompt.values)}
          >
            <span className="command-bar__options-name">{activePrompt.spec.name}:</span>
            <span className="command-bar__paren">(</span>
            {(activePrompt.spec.options ?? []).map((option) => {
              const current = activePrompt.values[option.key] ?? option.defaultValue;
              if (editingKey === option.key) {
                return (
                  <span key={option.key} className="command-option-edit">
                    <span style={{ color: "var(--text-1)" }}>{option.key}=</span>
                    <input
                      autoFocus
                      className="command-option-edit__input"
                      value={editDraft}
                      disabled={disabled}
                      spellCheck={false}
                      autoComplete="off"
                      aria-label={`Edit ${option.key}`}
                      onChange={(e) => setEditDraft(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          commitEdit(true);
                        } else if (e.key === "Escape") {
                          e.preventDefault();
                          cancelEdit();
                        }
                      }}
                      onBlur={() => {
                        if (!cancelEditRef.current) commitEdit(false);
                        cancelEditRef.current = false;
                      }}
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
                  title={`Set ${option.key} (${option.kind})`}
                  onClick={() => startEditOption(option.key, current)}
                >
                  <span className="command-option-pill__key">{option.key}=</span>
                  <span className="command-option-pill__value">{current}</span>
                </button>
              );
            })}
            <span className="command-bar__paren">)</span>
            <span className="command-bar__prompt-actions">
              <button
                type="button"
                className="command-prompt-btn command-prompt-btn--accept"
                disabled={disabled}
                title="Accept (Enter/Space on empty line)"
                onClick={() => void onAcceptPrompt()}
                style={iconBtnStyle}
              >
                <Check size={14} />
              </button>
              <button
                type="button"
                className="command-prompt-btn command-prompt-btn--cancel"
                disabled={disabled}
                title="Cancel (Esc)"
                onClick={onCancelPrompt}
                style={iconBtnStyle}
              >
                <X size={14} />
              </button>
            </span>
          </div>
        </div>
      )}

      {/* Command: line */}
      <div className="command-bar__row">
        <span className="command-bar__prompt">
          <Terminal size={13} /> Command:
        </span>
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
                padding: "0 10px",
                pointerEvents: "none",
                fontFamily: "var(--mono)",
                fontSize: 12.5,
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
            value={value}
            disabled={disabled}
            onChange={(e) => {
              setValue(e.target.value);
              setHighlight(-1);
              setDismissed(false);
              setHistoryIndex(null);
            }}
            onKeyDown={onInputKeyDown}
            placeholder={
              interactiveSession
                ? "Type value, x,y or Key=Value — Enter/RMB finish, Esc cancel…"
                : activePrompt
                  ? "Type Key=Value, or press Enter/Space to accept, Esc to cancel…"
                  : "Type a command — Box, ZE, Move 10,0,5… (Enter/Space on empty repeats)"
            }
            aria-label="Rhino command input"
            spellCheck={false}
            autoComplete="off"
            style={ghostSuffix ? { background: "transparent", position: "relative", zIndex: 1 } : undefined}
          />
          {showSuggestions && (
            <div role="listbox" aria-label="Command suggestions" className="command-bar__suggestions">
              {suggestions.map((spec, i) => (
                <button
                  key={spec.name}
                  type="button"
                  role="option"
                  aria-selected={i === safeHighlight || (safeHighlight < 0 && i === 0)}
                  className={`command-suggest-item${i === safeHighlight || (safeHighlight < 0 && i === 0) ? " is-highlighted" : ""}`}
                  disabled={disabled}
                  onMouseEnter={() => setHighlight(i)}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    run(spec.name);
                  }}
                >
                  <span className="command-suggest-item__name">
                    {highlightedName(spec.name, firstToken)}
                  </span>
                  {spec.aliases.length > 0 && (
                    <span className="command-suggest-item__aliases">
                      [{spec.aliases.join("] [")}]
                    </span>
                  )}
                  <span className="command-suggest-item__summary" title={spec.summary}>
                    {spec.summary}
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
          onClick={onRepeatLast}
          title={lastCommand ? `Repeat ${lastCommand} (Enter/Space on empty line)` : "No previous command"}
        >
          <History size={12} />
          Last: {lastCommand ?? "—"}
        </button>

        <button
          type="button"
          className="command-bar__icon-btn command-bar__expand-btn"
          aria-expanded={expanded}
          title={expanded ? "Show fewer history lines (2)" : "Show more history lines (6)"}
          onClick={() => setExpanded((v) => !v)}
          style={iconBtnStyle}
        >
          {expanded ? <ChevronDown size={15} /> : <ChevronUp size={15} />}
        </button>
        <button
          type="button"
          className="command-bar__icon-btn command-bar__clear-btn"
          disabled={disabled || !onClearLogs || logs.length === 0}
          title="Clear command history"
          onClick={onClearLogs}
          style={iconBtnStyle}
        >
          <Trash2 size={14} />
        </button>
      </div>
    </div>
  );
}
