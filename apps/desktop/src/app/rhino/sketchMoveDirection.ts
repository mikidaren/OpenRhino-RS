import { parseModelLength } from "../../core/measurement";
import type { InteractiveSessionState, RhinoUnitSystem } from "../../types/blueprint";

type Point = [number, number, number];
type Move = Pick<InteractiveSessionState, "commandName" | "pickedPoints" | "selectedTargetIds" | "componentTransform">;
type Scope = { document: object; revision: number; viewport: number };
type Witness = { point: Point; scope: Scope };

function equalScope(a: Scope, b: Scope) {
  return a.document === b.document && a.revision === b.revision && a.viewport === b.viewport;
}

export function isSketchMoveDirectionStep(move: Move | null): move is Move {
  return move?.commandName === "Move" && !move.componentTransform && move.pickedPoints.length === 1;
}

function hasDirection(base: Point, point: Point) {
  const length = Math.hypot(point[0] - base[0], point[1] - base[1], point[2] - base[2]);
  // Match the shared Move parser's fallback threshold without changing Rhino.
  return Number.isFinite(length) && length >= 1e-12;
}

export function createSketchMoveDirection() {
  // Only a pointer preview for this Move's second step can authorize length.
  // A fresh session never borrows the last command's hover direction.
  const moves = new WeakMap<Move, Witness>();
  return {
    preview(move: Move, point: Point, scope: Scope) {
      if (!isSketchMoveDirectionStep(move)) return;
      if (!hasDirection(move.pickedPoints[0]!, point)) {
        moves.delete(move);
        return;
      }
      moves.set(move, { point: [...point], scope: { ...scope } });
    },
    continue(move: Move, next: Move | null, scope: Scope) {
      // Retain a real preview when a typed correction only replaces the
      // session wrapper. Never carry it across a different base or target.
      if (!isSketchMoveDirectionStep(move) || !isSketchMoveDirectionStep(next)) return;
      const witness = moves.get(move);
      if (witness && equalScope(witness.scope, scope) &&
          move.pickedPoints[0]!.every((value, i) => value === next.pickedPoints[0]![i]) &&
          move.selectedTargetIds.length === next.selectedTargetIds.length &&
          move.selectedTargetIds.every((value, i) => value === next.selectedTargetIds[i])) moves.set(next, witness);
    },
    cursor(move: Move, text: string, units: RhinoUnitSystem, scope: Scope, locked?: Point) {
      if (!isSketchMoveDirectionStep(move) || parseModelLength(text, units) === null) return { kind: "unrestricted" } as const;
      if (locked && hasDirection(move.pickedPoints[0]!, locked)) return { kind: "aimed", cursor: locked } as const;
      const witness = moves.get(move);
      return witness && equalScope(witness.scope, scope)
        ? { kind: "aimed", cursor: witness.point } as const : { kind: "need-direction" } as const;
    },
  };
}
