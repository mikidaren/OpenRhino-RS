import { useRef, useState } from "react";
import { Terminal } from "lucide-react";

export const RHINO_COMMANDS = [
  "Box",
  "Cylinder",
  "Sphere",
  "Tower",
  "Pavilion",
  "Flange",
  "Build",
  "ExportSTEP",
  "ExportIGES",
  "ExportOBJ",
  "SyncFreeCAD",
  "Shaded",
  "Wireframe",
  "Ghosted",
  "XRay",
  "Help",
] as const;

export type RhinoCommand = (typeof RHINO_COMMANDS)[number];

export interface CommandBarProps {
  status: string;
  onCommand: (raw: string) => void | Promise<void>;
  disabled?: boolean;
}

export default function CommandBar({ status, onCommand, disabled = false }: CommandBarProps) {
  const [value, setValue] = useState("");
  const [history, setHistory] = useState<string[]>([]);
  const [historyIndex, setHistoryIndex] = useState<number | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  const run = (raw: string) => {
    const cmd = raw.trim();
    if (!cmd || disabled) return;
    setHistory((h) => [cmd, ...h.filter((x) => x !== cmd)].slice(0, 24));
    setHistoryIndex(null);
    setValue("");
    void onCommand(cmd);
    inputRef.current?.focus();
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowUp") {
      e.preventDefault();
      if (history.length === 0) return;
      const next = historyIndex === null ? 0 : Math.min(history.length - 1, historyIndex + 1);
      setHistoryIndex(next);
      setValue(history[next] ?? "");
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      if (historyIndex === null) return;
      const next = historyIndex - 1;
      if (next < 0) {
        setHistoryIndex(null);
        setValue("");
      } else {
        setHistoryIndex(next);
        setValue(history[next] ?? "");
      }
    }
  };

  return (
    <div className="command-bar">
      <div className="command-bar__row">
        <span className="command-bar__prompt">
          <Terminal size={13} /> Command:
        </span>
        <form
          className="command-bar__form"
          onSubmit={(e) => {
            e.preventDefault();
            run(value);
          }}
        >
          <input
            ref={inputRef}
            className="command-bar__input"
            value={value}
            disabled={disabled}
            onChange={(e) => setValue(e.target.value)}
            onKeyDown={onKeyDown}
            placeholder="Type a command — Box, Tower, Build, ExportSTEP, SyncFreeCAD, Help…  (↑ for history)"
            aria-label="Rhino command input"
            spellCheck={false}
            autoComplete="off"
          />
        </form>
        <span
          className={`command-bar__status${status.toLowerCase().includes("error") || status.toLowerCase().includes("failed") ? " is-error" : ""}`}
          title={status}
        >
          {status}
        </span>
      </div>
      <div className="command-bar__chips" aria-label="Command chips">
        {RHINO_COMMANDS.map((c) => (
          <button
            key={c}
            type="button"
            className="command-chip"
            disabled={disabled}
            onClick={() => run(c)}
            title={`Run ${c}`}
          >
            {c}
          </button>
        ))}
      </div>
    </div>
  );
}
