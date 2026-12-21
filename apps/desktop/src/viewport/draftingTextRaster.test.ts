import * as THREE from "three";
import { expect, it, vi } from "vitest";
import { buildDraftingGroup, type DraftingAnnotation } from "./drafting";
import { DraftingLayer } from "./draftingLayer";

function mockCanvases() {
  const draws: { text: string; color: string }[] = [];
  const createElement = vi.fn(() => {
    const ctx = {
      fillStyle: "",
      measureText: (value: string) => ({ width: value.length * 40 }),
      fillText(value: string) { draws.push({ text: value, color: this.fillStyle }); },
    };
    return { width: 0, height: 0, getContext: () => ctx };
  });
  vi.stubGlobal("document", { createElement });
  return { draws, createElement };
}

const label = (id: string, value: string, x = 0, height = 1): DraftingAnnotation => ({
  kind: "text", id, value, height, insertion: { x, y: 1, z: 2 },
});
const sprite = (group: THREE.Group, index: number) => group.children[index].children[0] as THREE.Sprite;
const texture = (group: THREE.Group, index: number) => sprite(group, index).material.map!;

it("rasterizes 2,808 labels as 16 white and one selected texture with every authored sprite intact", () => {
  const { draws, createElement } = mockCanvases();
  const annotations = Array.from({ length: 2_808 }, (_, i) =>
    label("label-" + i, "Label " + (i % 16), i * 4, 1 + i % 3));
  const before = structuredClone(annotations);
  const own = vi.fn();
  try {
    const group = buildDraftingGroup(annotations, "label-0", own);
    expect(group.children).toHaveLength(2_808);
    expect(new Set(group.children.map((_, i) => sprite(group, i))).size).toBe(2_808);
    expect(new Set(group.children.map((_, i) => sprite(group, i).material)).size).toBe(2_808);
    expect(new Set(group.children.map((_, i) => texture(group, i))).size).toBe(17);
    expect(own.mock.calls.filter(([resource]) => resource instanceof THREE.CanvasTexture)).toHaveLength(17);
    expect(createElement).toHaveBeenCalledTimes(18); // 17 raster canvases, one measurement canvas
    expect(draws.filter(d => d.color === "#ffffff")).toHaveLength(16);
    expect(draws.filter(d => d.color === "#ffc400")).toEqual([{ text: "Label 0", color: "#ffc400" }]);
    expect(texture(group, 16)).not.toBe(texture(group, 0));
    expect(texture(group, 17)).toBe(texture(group, 1));
    expect(sprite(group, 1).scale.y).toBe(2);
    expect(sprite(group, 17).scale.y).toBe(3);
    expect(sprite(group, 17).scale.x / sprite(group, 1).scale.x).toBeCloseTo(1.5);
    expect(group.children[17].children[1].userData).toMatchObject({ annotationId: "label-17", isHitHelper: true });
    expect(sprite(group, 17).userData.annotationId).toBe("label-17");
    expect(sprite(group, 17).position.toArray()).toEqual([68, 1, 2]);
    expect(sprite(group, 17).renderOrder).toBe(999);
    expect(annotations).toEqual(before);
  } finally { vi.unstubAllGlobals(); }
});

it("keys raw text exactly, isolates worktables and disposes a shared texture only once per generation", () => {
  mockCanvases();
  const a = new DraftingLayer(), b = new DraftingLayer();
  const sceneA = new THREE.Scene(), sceneB = new THREE.Scene();
  const annotations = [label("one", "一\r\n层"), label("two", "一\r\n层"), label("three", "一\n层")];
  try {
    const stale = a.replace(sceneA, annotations, null)!;
    b.replace(sceneB, annotations, null);
    const group = a.group!;
    const shared = texture(group, 0);
    const other = texture(b.group!, 0);
    expect(texture(group, 1)).toBe(shared);
    expect(texture(group, 2)).not.toBe(shared);
    expect(other).not.toBe(shared);
    const onOldTexture = vi.fn(), onOtherTexture = vi.fn(), onMaterial = vi.fn();
    shared.addEventListener("dispose", onOldTexture);
    other.addEventListener("dispose", onOtherTexture);
    sprite(group, 1).material.addEventListener("dispose", onMaterial);

    const release = a.replace(sceneA, annotations, "one")!;
    const replacement = a.group!;
    expect(replacement).not.toBe(group);
    expect(texture(replacement, 0)).not.toBe(texture(replacement, 1));
    expect(texture(replacement, 1)).not.toBe(shared);
    stale();
    expect(sceneA.children).toEqual([replacement]);
    expect(sceneB.children).toEqual([b.group]);
    expect(onOldTexture).toHaveBeenCalledOnce();
    expect(onMaterial).toHaveBeenCalledOnce();
    expect(onOtherTexture).not.toHaveBeenCalled();
    release();
    release();
    expect(a.group).toBeNull();
    b.clear();
    expect(onOtherTexture).toHaveBeenCalledOnce();
  } finally {
    a.clear();
    b.clear();
    vi.unstubAllGlobals();
  }
});

it("renders a selected Dot and its label under one pick owner at the authored elevation", () => {
  const {draws} = mockCanvases();
  const group = buildDraftingGroup([{
    id:"dot-1", kind:"dot", position:{x:2,y:-3,z:6}, radius:.4, text:"Riser",
  }], "dot-1");
  try {
    expect(group.children).toHaveLength(1);
    const owner = group.children[0];
    const sprite = owner.children.find(child => child instanceof THREE.Sprite);
    const marker = owner.children.find(child => child instanceof THREE.Mesh && child.visible);
    expect(marker?.position.toArray()).toEqual([2, -3, 6]);
    expect(sprite?.position.z).toBe(6);
    expect(sprite?.userData).toMatchObject({annotationId:"dot-1",dotOverlay:true});
    expect(marker?.userData).toMatchObject({annotationId:"dot-1",dotOverlay:true});
    expect(draws).toEqual([{text:"Riser",color:"#ffc400"}]);
  } finally { vi.unstubAllGlobals(); }
});
