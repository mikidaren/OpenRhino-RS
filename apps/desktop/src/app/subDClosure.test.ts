import { expect, it } from "vitest";
import { createSubDBoxCage } from "../core/geometry/subd";
import { hasClosedSubDCage } from "./subDClosure";

it("allows one oriented closed cage without changing its controls", () => {
  const cube = createSubDBoxCage();
  const before = JSON.stringify(cube);
  expect(hasClosedSubDCage(cube)).toBe(true);
  expect(JSON.stringify(cube)).toEqual(before);
});

it("rejects a missing, repeated, flipped or invalid face", () => {
  const cube = createSubDBoxCage();
  const [face, ...rest] = cube.faces;
  for (const faces of [rest, [...cube.faces, face!], [[...face!].reverse(), ...rest],
    [[0, 0, 3], ...rest], [[0, 3, 20], ...rest]]) {
    expect(hasClosedSubDCage({ ...cube, faces })).toBe(false);
  }
});

it("rejects two shells even when joined only at a single vertex", () => {
  const cube = createSubDBoxCage();
  for (const overlap of [0, 1]) {
    const other = createSubDBoxCage(10, 10, 10, [10, 10, 10]);
    const vertices = [...cube.vertices, ...other.vertices.slice(overlap)];
    const faces = [...cube.faces, ...other.faces.map(f => f.map(i => i < overlap ? 6 : i + 8 - overlap))];
    expect(hasClosedSubDCage({ ...cube, vertices, faces })).toBe(false);
  }
});
