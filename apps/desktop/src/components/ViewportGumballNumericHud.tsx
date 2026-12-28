import type { MutableRefObject } from "react";
import type { RhinoOptionsState } from "../types/blueprint";
import type { GumballNumericEntry } from "../viewport/gumballGesturePorts";
import { formatMeasurement } from "../core/measurement";

interface ViewportGumballNumericHudProps {
  pushPullUi: { distance: number; x: number; y: number; label?: string } | null;
  units: RhinoOptionsState["units"];
  gumballNumeric: Pick<GumballNumericEntry,"handle"|"x"|"y"|"preview"> | null;
  gumballNumericInputRef: MutableRefObject<HTMLInputElement | null>;
  gumballNumericText: string;
  setGumballNumericText: (value: string) => void;
  applyGumballNumericInput: () => void;
  cancelGumballNumericInput: () => void;
}

export function ViewportGumballNumericHud({
  pushPullUi,
  units,
  gumballNumeric,
  gumballNumericInputRef,
  gumballNumericText,
  setGumballNumericText,
  applyGumballNumericInput,
  cancelGumballNumericInput,
}: ViewportGumballNumericHudProps) {
  return (
    <>
      {/* Floating PushPull distance pill while dragging the sub-object Gumball */}
      {pushPullUi && (
        <div
          aria-hidden
          style={{
            position: "absolute",
            left: pushPullUi.x,
            top: pushPullUi.y,
            transform: "translate(14px, -28px)",
            zIndex: 10,
            pointerEvents: "none",
            background: "rgba(43, 30, 4, 0.88)",
            border: "1px solid rgba(255, 174, 0, 0.65)",
            color: "#ffe1a1",
            padding: "4px 10px",
            borderRadius: 999,
            fontSize: 11,
            fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
            fontVariantNumeric: "tabular-nums",
            fontWeight: 700,
            whiteSpace: "nowrap",
            boxShadow: "0 4px 14px rgba(0,0,0,0.35)",
          }}
        >
          {pushPullUi.label ?? "PushPull"} {pushPullUi.distance >= 0 ? "+" : ""}
          {formatMeasurement(Number(pushPullUi.distance.toPrecision(6)), 1, units)}
        </div>
      )}

      {/* Q-11B: Rhino 9 Gumball click-to-type numeric input (Enter applies
          the exact transform + undo, Escape/blur closes cleanly) */}
      {gumballNumeric && (
        <div
          role="group"
          aria-label="Gumball numeric input"
          onPointerDown={(e) => e.stopPropagation()}
          style={{
            position: "absolute",
            left: gumballNumeric.x,
            top: gumballNumeric.y,
            transform: "translate(12px, -50%)",
            zIndex: 30,
            display: "flex",
            alignItems: "center",
            gap: 5,
            background: "rgba(10, 14, 20, 0.92)",
            border: "1px solid rgba(94, 234, 212, 0.55)",
            borderRadius: 6,
            padding: "3px 7px",
            color: "#e6fff8",
            boxShadow: "0 4px 14px rgba(0,0,0,0.35)",
          }}
        >
          <span
            style={{
              fontSize: 10,
              fontWeight: 700,
              letterSpacing: 0.2,
              color: "#5eead4",
              fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
              whiteSpace: "nowrap",
            }}
          >
            {gumballNumeric.handle.kind === "rotate"
              ? "Rotate"
              : gumballNumeric.handle.kind === "scale"
                ? "Scale"
                : gumballNumeric.handle.kind === "extrude"
                  ? "Extrude"
                  : "Move"}
            {gumballNumeric.handle.axisIndex >= 0
              ? ` ${["X", "Y", "Z"][gumballNumeric.handle.axisIndex] ?? ""}`
              : ""}
          </span>
          <input
            ref={gumballNumericInputRef}
            value={gumballNumericText}
            aria-label="Gumball numeric value"
            autoComplete="off"
            onChange={(e) => {
              const text=e.target.value;
              setGumballNumericText(text);
              gumballNumeric.preview?.(text);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                applyGumballNumericInput();
              } else if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                cancelGumballNumericInput();
              }
            }}
            onBlur={() => cancelGumballNumericInput()}
            style={{
              width: 72,
              background: "transparent",
              border: "none",
              outline: "none",
              color: "#e6fff8",
              fontSize: 12,
              fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace",
              fontVariantNumeric: "tabular-nums",
            }}
          />
          <span style={{ fontSize: 10, color: "#5eead4" }}>
            {gumballNumeric.handle.kind === "rotate" ? "°" : gumballNumeric.handle.kind === "scale" ? "×" : ""}
          </span>
        </div>
      )}
    </>
  );
}
