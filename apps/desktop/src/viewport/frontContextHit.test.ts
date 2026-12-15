import { Object3D } from "three";
import { describe, expect, it } from "vitest";
import { frontContextHit } from "./frontContextHit";

function hit(distance: number, data: Record<string, unknown>, visible = true) {
  const object = new Object3D();
  object.visible = visible;
  object.userData = data;
  return { distance, object };
}

const wall = hit(3, { meshId: "wall" });
const line = hit(3, { curveId: "line" });
const back = hit(4, { meshId: "back" });
const allowed = () => true;

describe("front context hit", () => {
  it("treats only visible ray intersections as hits; no reuse of previous hover", () => {
    expect(frontContextHit([wall], [], allowed)).toEqual({ kind: "picked", type: "mesh", id: "wall" });
    expect(frontContextHit([], [], allowed)).toEqual({ kind: "view" });
    expect(frontContextHit([hit(1, { meshId: "hidden" }, false)], [], allowed)).toEqual({ kind: "view" });
  });

  it("uses actual distance with curve priority only on exact ties", () => {
    expect(frontContextHit([wall], [line], allowed)).toEqual({ kind: "picked", type: "curve", id: "line" });
    expect(frontContextHit([wall], [hit(3.00001, { curveId: "near" })], allowed))
      .toEqual({ kind: "picked", type: "mesh", id: "wall" });
  });

  it("never searches behind a locked or filtered foreground, including across types", () => {
    const unlocked = (_type: string, id: string) => id === "back";
    expect(frontContextHit([wall, back], [], unlocked)).toEqual({ kind: "blocked" });
    expect(frontContextHit([back], [line], unlocked)).toEqual({ kind: "blocked" });
    expect(frontContextHit([wall], [line], type => type === "curve")).toEqual({ kind: "blocked" });
    expect(frontContextHit([wall, back], [], (_type, id) => id !== "back"))
      .toEqual({ kind: "picked", type: "mesh", id: "wall" });
  });

  it("keeps renderer order for same-type ties and rejects malformed front facts", () => {
    expect(frontContextHit([wall, hit(3, { meshId: "second" })], [], allowed))
      .toEqual({ kind: "picked", type: "mesh", id: "wall" });
    for (const bad of [hit(1, {}), hit(1, { meshId: " " }), hit(NaN, { meshId: "wall" }), hit(-1, { meshId: "wall" })]) {
      expect(frontContextHit([bad, back], [], allowed)).toEqual({ kind: "blocked" });
    }
  });
});
