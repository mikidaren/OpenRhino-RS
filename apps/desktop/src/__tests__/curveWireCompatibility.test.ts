import { describe, expect, it } from "vitest";
import {
  pinsCompatibleForWire,
  type WirePinEndpoint,
} from "../components/BlueprintCanvas";
import type { PinType } from "../types/blueprint";
// @ts-expect-error -- Vite ?raw import
import rawCanvasSource from "../components/BlueprintCanvas.tsx?raw";

/**
 * transform.move ("Move") declares its geometry pins (id "geometry") as
 * Geometry, but at runtime it preserves the actual payload kind: a Curve fed
 * into Move — e.g. Rectangle's Curve output — stays a Curve on Move's output,
 * so it can feed Extrude's Curve input. Wiring must therefore accept
 * Curve <-> Geometry only when the Geometry side is the Move geometry pin,
 * in either direction (dragging from the Curve pin or from the Move pin),
 * while generic Geometry -> Curve stays rejected everywhere else.
 */

function endpoint(pinType: PinType, pinId: string, nodeKind?: string): WirePinEndpoint {
  return { pinType, pinId, nodeKind };
}

/* Real catalog endpoints for the Rectangle -> Move -> Extrude chain. */
const rectangleCurveOut = endpoint("Curve", "curve", "curve.rectangle");
const moveGeometryIn = endpoint("Geometry", "geometry", "transform.move");
const moveGeometryOut = endpoint("Geometry", "geometry", "transform.move");
const extrudeCurveIn = endpoint("Curve", "curve", "solid.extrude");

describe("pinsCompatibleForWire: transform.move Curve passthrough", () => {
  it("accepts a Curve from Rectangle into the Move geometry input (both drag directions)", () => {
    // Wired forwards: Rectangle output -> Move input.
    expect(pinsCompatibleForWire(rectangleCurveOut, moveGeometryIn)).toBe(true);
    // Drag started on the Move input pin and dropped on Rectangle's output.
    expect(pinsCompatibleForWire(moveGeometryIn, rectangleCurveOut)).toBe(true);
  });

  it("accepts a Curve from the Move geometry output into Extrude (both drag directions)", () => {
    // Wired forwards: Move output -> Extrude input.
    expect(pinsCompatibleForWire(moveGeometryOut, extrudeCurveIn)).toBe(true);
    // Drag started on Extrude's Curve input and dropped on Move's output.
    expect(pinsCompatibleForWire(extrudeCurveIn, moveGeometryOut)).toBe(true);
  });

  it("rejects generic Geometry -> Curve everywhere else", () => {
    // Another transform's geometry pin is not the exception.
    const rotateGeometry = endpoint("Geometry", "geometry", "transform.rotate_z");
    expect(pinsCompatibleForWire(rotateGeometry, extrudeCurveIn)).toBe(false);
    expect(pinsCompatibleForWire(extrudeCurveIn, rotateGeometry)).toBe(false);
    // A generic solid's Geometry output into a Curve input.
    const solidGeometryOut = endpoint("Geometry", "geometry", "solid.box");
    expect(pinsCompatibleForWire(solidGeometryOut, extrudeCurveIn)).toBe(false);
    expect(pinsCompatibleForWire(extrudeCurveIn, solidGeometryOut)).toBe(false);
    // Unknown owning node never qualifies for the exception.
    const unknownGeometry = endpoint("Geometry", "geometry");
    expect(pinsCompatibleForWire(rectangleCurveOut, unknownGeometry)).toBe(false);
    expect(pinsCompatibleForWire(unknownGeometry, rectangleCurveOut)).toBe(false);
  });

  it("requires the Move pin id to be exactly \"geometry\"", () => {
    const moveOtherPin = endpoint("Geometry", "offset", "transform.move");
    expect(pinsCompatibleForWire(rectangleCurveOut, moveOtherPin)).toBe(false);
    expect(pinsCompatibleForWire(moveOtherPin, extrudeCurveIn)).toBe(false);
  });

  it("does not extend the exception to list types or unrelated types", () => {
    const curveList = endpoint("CurveList", "curves", "curve.rectangle");
    const geometryListOut = endpoint("GeometryList", "geometry", "transform.move");
    expect(pinsCompatibleForWire(moveGeometryIn, curveList)).toBe(false);
    expect(pinsCompatibleForWire(curveList, moveGeometryIn)).toBe(false);
    expect(pinsCompatibleForWire(geometryListOut, extrudeCurveIn)).toBe(false);
    expect(pinsCompatibleForWire(extrudeCurveIn, geometryListOut)).toBe(false);
    const floatIn = endpoint("Float", "width", "curve.rectangle");
    expect(pinsCompatibleForWire(moveGeometryIn, floatIn)).toBe(false);
    expect(pinsCompatibleForWire(floatIn, moveGeometryOut)).toBe(false);
  });

  it("keeps all other validation unchanged", () => {
    // Same-type pairs, including generic Geometry <-> Geometry and Curve <-> Curve.
    expect(pinsCompatibleForWire(rectangleCurveOut, extrudeCurveIn)).toBe(true);
    const genericGeometry = endpoint("Geometry", "geometry", "solid.box");
    expect(pinsCompatibleForWire(genericGeometry, moveGeometryOut)).toBe(true);
    // Numeric interchange and single<->list base-type rules survive as before.
    expect(pinsCompatibleForWire(endpoint("Float", "a"), endpoint("Int", "b"))).toBe(true);
    expect(pinsCompatibleForWire(endpoint("Float", "b"), endpoint("FloatList", "a"))).toBe(true);
    expect(pinsCompatibleForWire(endpoint("CurveList", "a"), rectangleCurveOut)).toBe(true);
    expect(pinsCompatibleForWire(endpoint("GeometryList", "a"), genericGeometry)).toBe(true);
    // Exec stays exec-only; unrelated mismatches stay rejected.
    expect(pinsCompatibleForWire(endpoint("Exec", "then"), endpoint("Exec", "execute"))).toBe(true);
    expect(pinsCompatibleForWire(endpoint("Exec", "then"), endpoint("Float", "a"))).toBe(false);
    expect(pinsCompatibleForWire(endpoint("Float", "a"), endpoint("Bool", "b"))).toBe(false);
    expect(pinsCompatibleForWire(endpoint("Vec3", "center"), rectangleCurveOut)).toBe(false);
  });
});

/* ------------------------------------------------------------------ */
/* Canvas wiring: both validators must route through the helper        */
/* ------------------------------------------------------------------ */

function segment(source: string, startMarker: string, endMarker: string): string {
  const start = source.indexOf(startMarker);
  const end = start >= 0 ? source.indexOf(endMarker, start) : -1;
  expect(start, `missing marker ${startMarker}`).toBeGreaterThanOrEqual(0);
  expect(end, `missing marker ${endMarker} after ${startMarker}`).toBeGreaterThan(start);
  return source.slice(start, end);
}

describe("BlueprintCanvas Curve/Geometry wiring", () => {
  const source = rawCanvasSource as string;

  it("createWire resolves both endpoint node kinds and validates via pinsCompatibleForWire", () => {
    const createWireBody = segment(
      source,
      "const createWire",
      "/* ---------------- window pointer handling",
    );
    expect(createWireBody).toContain("pinsCompatibleForWire(");
    expect(createWireBody).toContain("nodeKind: g.nodes.find((n) => n.id === fromNode)?.kind");
    expect(createWireBody).toContain("nodeKind: g.nodes.find((n) => n.id === toNode)?.kind");
  });

  it("drag hover validation uses pinsCompatibleForWire with the drag and hit endpoint kinds", () => {
    const onMoveBody = segment(source, "const onMove", "const onUp");
    expect(onMoveBody).toContain("pinsCompatibleForWire(");
    expect(onMoveBody).toContain("pinId: drag.fromPin");
    expect(onMoveBody).toContain("pinId: hit.pinId");
    expect(onMoveBody).toContain("nodeKind: dragNodeKind");
    expect(onMoveBody).toContain("nodeKind: hitNodeKind");
  });
});
