import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import RhinoLayerPanel, { type LayerEntry } from "./RhinoLayerPanel";

function countButton(layer: Partial<LayerEntry>, count = 3, language: "zh-CN" | "en" = "en") {
  const noop = () => {};
  const html = renderToStaticMarkup(<RhinoLayerPanel language={language}
    activeLayer="Default" layers={[{ name: "A-WALL", visible: true, locked: false, color: "#fff", ...layer }]}
    objectCounts={{ "A-WALL": count }} onSelectActiveLayer={noop} onToggleVisible={noop}
    onToggleLocked={noop} onChangeColor={noop} onAddLayer={noop} onDeleteLayer={noop}
    onSelectLayerObjects={noop} />);
  return html.split('data-testid="layer-select-objects"')[1].split("</button>")[0];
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
