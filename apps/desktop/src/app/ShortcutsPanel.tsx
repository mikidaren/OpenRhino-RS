import { useState } from "react";
import type { CSSProperties } from "react";
import { RHINO_COMMAND_CATALOG } from "../rhino/commands";

const MOUSE_SHORTCUTS: [string, string][] = [
  ["RMB drag", "Orbit in Perspective / Pan in parallel views"],
  ["Shift+RMB drag", "Pan / Orbit — inverse of plain RMB"],
  ["Ctrl+RMB drag", "Dolly zoom (vertical)"],
  ["MMB drag", "Pan (middle-drag), never browser autoscroll"],
  ["MMB click", "Middle-Mouse Popup Toolbar (pin/drag it)"],
  ["RMB click (<4px)", "Repeat last command (Enter/Space equivalent)"],
  ["LMB drag L→R", "Blue Window box-select (fully inside)"],
  ["LMB drag R→L", "Green Crossing box-select (intersecting)"],
  ["LMB click", "Pick object (Shift = toggle, Ctrl = remove)"],
  ["Wheel", "Zoom the pane under the cursor"],
];

const KEYBOARD_SHORTCUTS: [string, string][] = [
  ["Type anywhere", "Seeds the Command: line (Rhino type-to-command)"],
  ["Enter / Space (empty)", "Accept active prompt, otherwise repeat last command"],
  ["Esc", "Cancel command / prompt → close popup → clear selection"],
  ["Delete / Backspace", "Delete selected objects (or the selected Blueprint node)"],
  ["Ctrl+Z", "Undo"],
  ["Ctrl+Y / Ctrl+Shift+Z", "Redo"],
  ["Ctrl+A", "SelAll"],
  ["Ctrl+C", "Copy selection (offset duplicate)"],
  ["Ctrl+V", "Paste as offset copy"],
  ["Ctrl+D", "Duplicate selection in place"],
  ["Ctrl+H / Ctrl+Alt+H", "Hide / Show"],
  ["Ctrl+Shift+E / Ctrl+Shift+S", "ZoomExtents / ZoomSelected"],
  ["Ctrl+B", "Build (evaluate the Blueprint)"],
  ["Ctrl+,", "Options (Rhino Options dialog)"],
  ["F1", "Help / this shortcuts panel"],
  ["F3", "Osnap toggle"],
  ["F4", "Toggle the UE Blueprint split"],
  ["F7 / F8 / F9", "Grid / Ortho / Grid Snap"],
  ["F10 / F11", "PointsOn / PointsOff (control points)"],
];

export default function ShortcutsPanel() {
  const [filter, setFilter] = useState("");
  const q = filter.trim().toLowerCase();
  const match = (s: string) => !q || s.toLowerCase().includes(q);

  const mouse = MOUSE_SHORTCUTS.filter(([k, d]) => match(`${k} ${d}`));
  const keys = KEYBOARD_SHORTCUTS.filter(([k, d]) => match(`${k} ${d}`));
  const aliases = RHINO_COMMAND_CATALOG.filter(
    (s) => s.aliases.length > 0 && match(`${s.name} ${s.aliases.join(" ")} ${s.summary} ${s.shortcut ?? ""}`),
  );
  const specs = RHINO_COMMAND_CATALOG.filter(
    (s) => s.shortcut && match(`${s.name} ${s.shortcut} ${s.summary}`),
  );

  const rowStyle: CSSProperties = {
    display: "flex",
    gap: 8,
    padding: "4px 2px",
    borderBottom: "1px solid var(--line)",
    fontSize: 11.5,
    lineHeight: 1.45,
  };
  const headStyle: CSSProperties = {
    fontSize: 10,
    fontWeight: 800,
    letterSpacing: "0.09em",
    textTransform: "uppercase",
    color: "var(--text-3)",
    padding: "10px 2px 4px",
  };

  return (
    <div>
      <input
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
        placeholder="Search mouse, keys, aliases…"
        aria-label="Search shortcuts and aliases"
        spellCheck={false}
        autoComplete="off"
        style={{
          width: "100%",
          boxSizing: "border-box",
          padding: "6px 9px",
          borderRadius: 7,
          border: "1px solid var(--line-strong)",
          background: "#0d1117",
          color: "var(--text-0)",
          fontSize: 12,
        }}
      />
      {mouse.length > 0 && (
        <>
          <div style={headStyle}>Mouse</div>
          {mouse.map(([k, d]) => (
            <div key={k} style={rowStyle}>
              <span style={{ fontFamily: "var(--mono)", color: "var(--amber)", flex: "none", minWidth: 128 }}>{k}</span>
              <span style={{ color: "var(--text-1)" }}>{d}</span>
            </div>
          ))}
        </>
      )}
      {keys.length > 0 && (
        <>
          <div style={headStyle}>Keyboard</div>
          {keys.map(([k, d]) => (
            <div key={k} style={rowStyle}>
              <span style={{ fontFamily: "var(--mono)", color: "var(--amber)", flex: "none", minWidth: 128 }}>{k}</span>
              <span style={{ color: "var(--text-1)" }}>{d}</span>
            </div>
          ))}
        </>
      )}
      {aliases.length > 0 && (
        <>
          <div style={headStyle}>Command Aliases ({aliases.length})</div>
          {aliases.map((s) => (
            <div key={s.name} style={rowStyle}>
              <span style={{ fontFamily: "var(--mono)", color: "#8fe3a8", flex: "none", minWidth: 128 }}>
                {s.name} <span style={{ color: "var(--text-3)" }}>[{s.aliases.join("] [")}]</span>
              </span>
              <span style={{ color: "var(--text-1)" }}>{s.summary}</span>
            </div>
          ))}
        </>
      )}
      {specs.length > 0 && (
        <>
          <div style={headStyle}>Command Shortcuts</div>
          {specs.map((s) => (
            <div key={s.name} style={rowStyle}>
              <span style={{ fontFamily: "var(--mono)", color: "var(--amber)", flex: "none", minWidth: 128 }}>
                {s.shortcut}
              </span>
              <span style={{ color: "var(--text-1)" }}>
                {s.name} — {s.summary}
              </span>
            </div>
          ))}
        </>
      )}
      {mouse.length + keys.length + aliases.length + specs.length === 0 && (
        <p style={{ color: "var(--text-2)", fontSize: 12, padding: "10px 2px" }}>
          No shortcuts match “{filter}”.
        </p>
      )}
    </div>
  );
}
