import { useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import { Check, ChevronDown, ChevronUp, History, Terminal, Trash2, X } from "lucide-react";
import type { CommandLogEntry } from "../types/blueprint";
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
      <strong style={{ color: "var(--amber)" }}>{name.slice(0, p.length)}</strong>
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

  // Keep the Rhino command history pinned to its newest lines.
  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [logs, expanded]);

  const firstToken = value.trim().split(/\s+/)[0] ?? "";
  const suggestions = useMemo< RhinoCommandSpec[]>(() => {
    if (activePrompt) return [];
    const text = value.trim();
    if (!text || /\s/.test(text)) return [];
    return suggestCommands(firstToken, 8);
  }, [activePrompt, value, firstToken]);

  const showSuggestions = !dismissed && firstToken.length > 0 && suggestions.length > 0;
  const safeHighlight =
    highlight >= suggestions.length ? suggestions.length - 1 : highlight;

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

  const submitCurrent = () => {
    if (disabled) return;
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
    if (showSuggestions && safeHighlight >= 0) {
      const picked = suggestions[safeHighlight];
      if (picked) {
        run(picked.name);
        return;
      }
    }
    run(text);
  };

  const handleSpace = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (disabled) return;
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
    }
  };

  const onInputKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (disabled) return;

    if (e.key === "Escape") {
      e.preventDefault();
      if (editingKey) {
        setEditingKey(null);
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
      if (showSuggestions && suggestions.length > 0) {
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

  const visibleLogs = logs.slice(expanded ? -7 : -3);

  return (
    <div className="command-bar">
      {/* Rhino command history — 3 lines, expandable to 7 */}
      <div
        ref={logRef}
        aria-label="Command history"
        style={{
          height: expanded ? 148 : 70,
          overflowY: "auto",
          padding: "6px 12px",
          display: "flex",
          flexDirection: "column",
          gap: 2,
          fontFamily: "var(--mono)",
          fontSize: 11.5,
          lineHeight: "18px",
        }}
      >
        {visibleLogs.length === 0 ? (
          <div style={{ color: "var(--text-3)" }}>
            No commands yet — type below, or press Enter/Space on an empty line to repeat the last command.
          </div>
        ) : (
          visibleLogs.map((entry) => (
            <div
              key={entry.id}
              style={{ display: "flex", gap: 10, color: logColor(entry.kind) }}
            >
              <span style={{ color: "var(--text-3)", flex: "none" }}>{entry.time}</span>
              <span style={{ overflowWrap: "anywhere" }}>{entry.text}</span>
            </div>
          ))
        )}
      </div>

      {/* Active interactive prompt: Rhino's clickable ( Key=Value … ) options bar */}
      {activePrompt && (
        <div style={{ padding: "2px 12px 4px" }}>
          <div
            style={{
              fontFamily: "var(--mono)",
              fontSize: 11.5,
              color: "var(--text-2)",
              overflowWrap: "anywhere",
            }}
          >
            {activePrompt.spec.prompt}
          </div>
          <div
            aria-label="Command options"
            title={formatCommandOptions(activePrompt.spec, activePrompt.values)}
            style={{
              display: "flex",
              flexWrap: "wrap",
              alignItems: "center",
              gap: 4,
              marginTop: 3,
              fontFamily: "var(--mono)",
              fontSize: 12.5,
            }}
          >
            <span style={{ color: "var(--amber)", fontWeight: 700 }}>
              {activePrompt.spec.name}:
            </span>
            <span style={{ color: "var(--text-3)" }}>(</span>
            {(activePrompt.spec.options ?? []).map((option) => {
              const current = activePrompt.values[option.key] ?? option.defaultValue;
              if (editingKey === option.key) {
                return (
                  <span
                    key={option.key}
                    style={{ display: "inline-flex", alignItems: "center", gap: 2 }}
                  >
                    <span style={{ color: "var(--text-1)" }}>{option.key}=</span>
                    <input
                      autoFocus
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
                      style={{
                        width: `${Math.max(5, editDraft.length + 2)}ch`,
                        background: "#090c10",
                        border: "1px solid var(--accent)",
                        borderRadius: 4,
                        padding: "2px 5px",
                        fontFamily: "var(--mono)",
                        fontSize: 12,
                        color: "#e8f0f8",
                      }}
                    />
                  </span>
                );
              }
              return (
                <button
                  key={option.key}
                  type="button"
                  disabled={disabled}
                  title={`Set ${option.key} (${option.kind})`}
                  onClick={() => startEditOption(option.key, current)}
                  style={{
                    fontFamily: "var(--mono)",
                    fontSize: 12.5,
                    padding: "2px 6px",
                    borderRadius: 5,
                    border: "1px solid transparent",
                    background: "transparent",
                    color: "var(--text-2)",
                  }}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.borderColor = "var(--line-strong)";
                    e.currentTarget.style.color = "#bfe3ff";
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.borderColor = "transparent";
                    e.currentTarget.style.color = "var(--text-2)";
                  }}
                >
                  {option.key}=
                  <span style={{ color: "#8fe3a8", fontWeight: 700 }}>{current}</span>
                </button>
              );
            })}
            <span style={{ color: "var(--text-3)" }}>)</span>
            <button
              type="button"
              disabled={disabled}
              title="Accept (Enter/Space on empty line)"
              onClick={() => void onAcceptPrompt()}
              style={{ ...iconBtnStyle, color: "#8fe3a8" }}
            >
              <Check size={14} />
            </button>
            <button
              type="button"
              disabled={disabled}
              title="Cancel (Esc)"
              onClick={onCancelPrompt}
              style={{ ...iconBtnStyle, color: "#ff8a80" }}
            >
              <X size={14} />
            </button>
          </div>
        </div>
      )}

      {/* Command: line */}
      <div className="command-bar__row">
        <span className="command-bar__prompt">
          <Terminal size={13} /> Command:
        </span>
        <div style={{ flex: 1, minWidth: 120, position: "relative" }}>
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
              activePrompt
                ? "Type Key=Value, or press Enter/Space to accept, Esc to cancel…"
                : "Type a command — Box, ZE, Move 10,0,5… (Enter/Space on empty repeats)"
            }
            aria-label="Rhino command input"
            spellCheck={false}
            autoComplete="off"
          />
          {showSuggestions && (
            <div
              role="listbox"
              aria-label="Command suggestions"
              style={{
                position: "absolute",
                left: 0,
                bottom: "calc(100% + 6px)",
                minWidth: 330,
                maxWidth: 480,
                maxHeight: 244,
                overflowY: "auto",
                padding: 4,
                borderRadius: 8,
                border: "1px solid var(--line-strong)",
                background: "var(--bg-3)",
                boxShadow: "0 18px 44px rgba(0,0,0,0.6)",
                zIndex: 30,
              }}
            >
              {suggestions.map((spec, i) => (
                <button
                  key={spec.name}
                  type="button"
                  role="option"
                  aria-selected={i === safeHighlight}
                  disabled={disabled}
                  onMouseEnter={() => setHighlight(i)}
                  onMouseDown={(e) => {
                    e.preventDefault();
                    run(spec.name);
                  }}
                  style={{
                    width: "100%",
                    display: "flex",
                    alignItems: "baseline",
                    gap: 8,
                    padding: "5px 8px",
                    border: "none",
                    borderRadius: 6,
                    background: i === safeHighlight ? "var(--accent-soft)" : "transparent",
                    color: i === safeHighlight ? "#fff" : "var(--text-1)",
                    textAlign: "left",
                    fontSize: 12,
                  }}
                >
                  <span style={{ fontFamily: "var(--mono)", fontWeight: 700, flex: "none" }}>
                    {highlightedName(spec.name, firstToken)}
                  </span>
                  {spec.aliases.length > 0 && (
                    <span
                      style={{
                        fontFamily: "var(--mono)",
                        fontSize: 10.5,
                        color: i === safeHighlight ? "#cfe8ff" : "var(--text-3)",
                        flex: "none",
                      }}
                    >
                      [{spec.aliases.join("] [")}]
                    </span>
                  )}
                  <span
                    style={{
                      flex: 1,
                      minWidth: 0,
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                      color: i === safeHighlight ? "#e6f3ff" : "var(--text-2)",
                    }}
                    title={spec.summary}
                  >
                    {spec.summary}
                  </span>
                  {spec.shortcut && (
                    <span
                      style={{
                        fontFamily: "var(--mono)",
                        fontSize: 10,
                        color: i === safeHighlight ? "#cfe8ff" : "var(--text-3)",
                        flex: "none",
                      }}
                    >
                      {spec.shortcut}
                    </span>
                  )}
                  <span
                    style={{
                      fontSize: 9,
                      fontWeight: 700,
                      letterSpacing: "0.06em",
                      textTransform: "uppercase",
                      color: i === safeHighlight ? "#cfe8ff" : "var(--text-3)",
                      flex: "none",
                    }}
                  >
                    {spec.category}
                  </span>
                </button>
              ))}
            </div>
          )}
        </div>

        <button
          type="button"
          disabled={disabled || !lastCommand}
          onClick={onRepeatLast}
          title={lastCommand ? `Repeat ${lastCommand} (Enter/Space on empty line)` : "No previous command"}
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 5,
            padding: "4px 9px",
            borderRadius: 999,
            border: "1px solid var(--line-strong)",
            background: "#0d1117",
            color: lastCommand ? "var(--amber)" : "var(--text-3)",
            fontFamily: "var(--mono)",
            fontSize: 10.5,
            whiteSpace: "nowrap",
          }}
        >
          <History size={12} />
          Last: {lastCommand ?? "—"}
        </button>

        <button
          type="button"
          aria-expanded={expanded}
          title={expanded ? "Show fewer history lines (3)" : "Show more history lines (7)"}
          onClick={() => setExpanded((v) => !v)}
          style={iconBtnStyle}
        >
          {expanded ? <ChevronDown size={15} /> : <ChevronUp size={15} />}
        </button>
        <button
          type="button"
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
