import { describe, expect, it } from "vitest";
import * as THREE from "three";
import {
  GUMBALL_NUMERIC_CLICK_MAX_PX,
  buildGumballNumericTransform,
  isGumballClickMovement,
  parseGumballNumericExpression,
} from "../viewport/rhinoGumball";
import type { RhinoGumballHandleInfo } from "../viewport/rhinoGumball";

function handle(
  kind: RhinoGumballHandleInfo["kind"],
  axisIndex: number,
): RhinoGumballHandleInfo {
  const axes = [new THREE.Vector3(1, 0, 0), new THREE.Vector3(0, 1, 0), new THREE.Vector3(0, 0, 1)];
  const axisLocal = kind === "scale" && axisIndex >= 0 ? axes[axisIndex]!.clone().negate() : (axes[Math.max(axisIndex, 0)] ?? axes[2]!).clone();
  return { kind, axisLocal, axisIndex };
}

const moveX = handle("move", 0);
const moveY = handle("move", 1);
const moveZ = handle("move", 2);
const rotateX = handle("rotate", 0);
const rotateZ = handle("rotate", 2);
const scaleY = handle("scale", 1);
const extrudeDot = handle("extrude", 2);

describe("parseGumballNumericExpression", () => {
  it("parses signed floats", () => {
    expect(parseGumballNumericExpression("-5.5")).toBeCloseTo(-5.5, 12);
    expect(parseGumballNumericExpression("+3")).toBe(3);
    expect(parseGumballNumericExpression(".5")).toBe(0.5);
    expect(parseGumballNumericExpression("5.")).toBe(5);
  });

  it("parses plain integers and decimals", () => {
    expect(parseGumballNumericExpression("45")).toBe(45);
    expect(parseGumballNumericExpression("1.5")).toBe(1.5);
    expect(parseGumballNumericExpression("0")).toBe(0);
  });

  it("evaluates multiplication and division", () => {
    expect(parseGumballNumericExpression("2*3")).toBe(6);
    expect(parseGumballNumericExpression("10/4")).toBe(2.5);
  });

  it("honors precedence, parentheses, and left associativity", () => {
    expect(parseGumballNumericExpression("2+3*4")).toBe(14);
    expect(parseGumballNumericExpression("(2+3)*2")).toBe(10);
    expect(parseGumballNumericExpression("10-2-3")).toBe(5);
    expect(parseGumballNumericExpression("-(2*3)")).toBe(-6);
  });

  it("ignores surrounding whitespace and supports exponents", () => {
    expect(parseGumballNumericExpression("  2 * 3 ")).toBe(6);
    expect(parseGumballNumericExpression("1e2")).toBe(100);
    expect(parseGumballNumericExpression("-1.5e-1")).toBeCloseTo(-0.15, 12);
  });

  it("rejects empty and non-numeric input", () => {
    expect(parseGumballNumericExpression("")).toBeNull();
    expect(parseGumballNumericExpression("   ")).toBeNull();
    expect(parseGumballNumericExpression("abc")).toBeNull();
    expect(parseGumballNumericExpression(".")).toBeNull();
  });

  it("rejects malformed expressions and trailing garbage", () => {
    expect(parseGumballNumericExpression("2+")).toBeNull();
    expect(parseGumballNumericExpression("2**3")).toBeNull();
    expect(parseGumballNumericExpression("2 3")).toBeNull();
    expect(parseGumballNumericExpression("(2+3")).toBeNull();
    expect(parseGumballNumericExpression("2+3)")).toBeNull();
  });

  it("rejects division by zero and non-finite results", () => {
    expect(parseGumballNumericExpression("10/0")).toBeNull();
    expect(parseGumballNumericExpression("1e999")).toBeNull();
  });
});

describe("buildGumballNumericTransform — move", () => {
  it("translates exactly along +X by the typed distance", () => {
    const t = buildGumballNumericTransform(moveX, 5);
    expect(t).not.toBeNull();
    expect(t!.mode).toBe("translate");
    expect(t!.translate).toEqual([5, 0, 0]);
    expect(t!.distance).toBe(5);
    expect(t!.scale).toEqual([1, 1, 1]);
    expect(t!.rotateDeg).toEqual([0, 0, 0]);
  });

  it("translates exactly along -Y for a negative value", () => {
    const t = buildGumballNumericTransform(moveY, -2.5);
    expect(t!.translate).toEqual([0, -2.5, 0]);
    expect(t!.axisWorld).toEqual([0, 1, 0]);
  });

  it("uses the supplied world axis for rotated pivots", () => {
    const t = buildGumballNumericTransform(moveZ, 3, { axisWorld: [0, 0, 1] });
    expect(t!.translate).toEqual([0, 0, 3]);
    const rotated = buildGumballNumericTransform(moveX, 2, {
      axisWorld: new THREE.Vector3(0, 1, 0),
    });
    expect(rotated!.translate).toEqual([0, 2, 0]);
  });
});

describe("buildGumballNumericTransform — rotate", () => {
  it("rotates exactly by the typed degrees about Z", () => {
    const t = buildGumballNumericTransform(rotateZ, 45);
    expect(t!.mode).toBe("rotate");
    expect(t!.angleDeg).toBe(45);
    expect(t!.rotateDeg).toEqual([0, 0, 45]);
    expect(t!.axisWorld).toEqual([0, 0, 1]);
    expect(t!.translate).toEqual([0, 0, 0]);
  });

  it("rotates exactly by negative degrees about X", () => {
    const t = buildGumballNumericTransform(rotateX, -90);
    expect(t!.angleDeg).toBe(-90);
    expect(t!.rotateDeg).toEqual([-90, 0, 0]);
  });
});

describe("buildGumballNumericTransform — scale", () => {
  it("scales exactly by the typed factor on the handle axis", () => {
    const t = buildGumballNumericTransform(scaleY, 2);
    expect(t!.mode).toBe("scale");
    expect(t!.scale).toEqual([1, 2, 1]);
    expect(t!.translate).toEqual([0, 0, 0]);
    expect(t!.angleDeg).toBe(0);
  });

  it("supports fractional shrink factors", () => {
    const t = buildGumballNumericTransform(handle("scale", 0), 0.5);
    expect(t!.scale).toEqual([0.5, 1, 1]);
  });

  it("rejects zero and negative scale factors", () => {
    expect(buildGumballNumericTransform(scaleY, 0)).toBeNull();
    expect(buildGumballNumericTransform(scaleY, -1)).toBeNull();
  });
});

describe("buildGumballNumericTransform — extrude", () => {
  it("extrudes exactly along +Z by the typed distance", () => {
    const t = buildGumballNumericTransform(extrudeDot, 3.5);
    expect(t!.mode).toBe("extrude");
    expect(t!.distance).toBe(3.5);
    expect(t!.translate).toEqual([0, 0, 3.5]);
    expect(t!.axisWorld).toEqual([0, 0, 1]);
  });

  it("extrudes exactly in the negative direction", () => {
    const t = buildGumballNumericTransform(extrudeDot, -2);
    expect(t!.distance).toBe(-2);
    expect(t!.translate).toEqual([0, 0, -2]);
  });
});

describe("buildGumballNumericTransform — invalid input", () => {
  it("returns null for plane and center handles (no single numeric value)", () => {
    expect(buildGumballNumericTransform(handle("plane", 2), 5)).toBeNull();
    expect(buildGumballNumericTransform(handle("center", -1), 5)).toBeNull();
  });

  it("returns null for non-finite values and degenerate axes", () => {
    expect(buildGumballNumericTransform(moveX, Number.NaN)).toBeNull();
    expect(buildGumballNumericTransform(moveX, Number.POSITIVE_INFINITY)).toBeNull();
    const degenerate: RhinoGumballHandleInfo = {
      kind: "move",
      axisLocal: new THREE.Vector3(0, 0, 0),
      axisIndex: 0,
    };
    expect(buildGumballNumericTransform(degenerate, 5)).toBeNull();
  });

  it("end-to-end: parse then build an exact move", () => {
    const value = parseGumballNumericExpression("2*3");
    expect(value).toBe(6);
    const t = buildGumballNumericTransform(moveX, value!);
    expect(t!.translate).toEqual([6, 0, 0]);
  });
});

describe("isGumballClickMovement", () => {
  it("is true below 4px and false at/above it", () => {
    expect(GUMBALL_NUMERIC_CLICK_MAX_PX).toBe(4);
    expect(isGumballClickMovement(0, 0)).toBe(true);
    expect(isGumballClickMovement(2, 2)).toBe(true);
    expect(isGumballClickMovement(4, 0)).toBe(false);
    expect(isGumballClickMovement(3, 3)).toBe(false);
    expect(isGumballClickMovement(Number.NaN, 0)).toBe(false);
  });
});
