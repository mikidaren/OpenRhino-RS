import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import RhinoLayerPanel, { type LayerEntry } from "./RhinoLayerPanel";

function layerPanel(layer: Partial<LayerEntry>, count = 3, language: "zh-CN" | "en" = "en") {
  const noop = () => {};
  return renderToStaticMarkup(<RhinoLayerPanel language={language}
    activeLayer="Default" layers={[{ name: "A-WALL", visible: true, locked: false, color: "#fff", ...layer }]}
    objectCounts={{ "A-WALL": count }} onSelectActiveLayer={noop} onToggleVisible={noop}
    onToggleLocked={noop} onChangeColor={noop} onAddLayer={noop} onDeleteLayer={noop}
    onSelectLayerObjects={noop} />);
}
function countButton(layer: Partial<LayerEntry>, count = 3, language: "zh-CN" | "en" = "en") {
  return layerPanel(layer, count, language).split('data-testid="layer-select-objects"')[1].split("</button>")[0];
}

it("keeps layer totals visible but disallows replacing selection from hidden or locked layers", () => {
  for (const state of [{visible:false}, {locked:true}]) {
    const button = countButton(state);
    expect(button).toContain('disabled=""');
    expect(button).toContain("A-WALL");
    expect(button).toContain(">3");
    expect(button).not.toContain("Select all");
  }
  expect(countButton({}, 0)).toContain('disabled=""');
});

it("describes the count as a total, not a guarantee that every member is selectable", () => {
  const button = countButton({});
  expect(button).not.toContain('disabled=""');
  expect(button).toContain("Select visible, unlocked objects");
  expect(countButton({}, 3, "zh-CN")).toContain("选择可见且未锁定的对象");
});

it.each([
  [{ visible: false }, "Show layer A-WALL", "Show this layer first"],
  [{ locked: true }, "Unlock layer A-WALL", "Unlock this layer first"],
] as const)("only disables making a restricted layer current (%o)", (state, action, hint) => {
  const html = layerPanel(state);
  const button = (label: string) => {
    const found = [...html.matchAll(/<button[^>]+>/g)].find(m => m[0].includes(`aria-label="${label}"`));
    expect(found).toBeDefined();
    return found![0];
  };
  expect(button("A-WALL")).toContain('disabled=""');
  expect(button("A-WALL")).toContain(hint);
  expect(button("Set current layer: A-WALL")).toContain('disabled=""');
  expect(button(action)).not.toContain('disabled=""');
});
