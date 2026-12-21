import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import RhinoLayerPanel, { type LayerEntry } from "./RhinoLayerPanel";
import {
  RhinoLayerRowIcon,
  RhinoLayerToolIcon,
  type RhinoLayerToolIconKind,
} from "./RhinoLayerToolIcons";

const TOOL_KINDS: RhinoLayerToolIconKind[] = [
  "newLayer",
  "newSublayer",
  "delete",
  "moveUp",
  "moveDown",
  "filter",
  "tools",
];
const FORBIDDEN_EMOJI = ["👁", "🔒", "🔓", "🔍"];

function panelHtml(layer: Partial<LayerEntry> = {}, isolate = false): string {
  const noop = () => {};
  return renderToStaticMarkup(
    <RhinoLayerPanel
      activeLayer="Default"
      layers={[{ name: "A-WALL", visible: true, locked: false, color: "#fff", ...layer }]}
      objectCounts={{ "A-WALL": 3 }}
      onSelectActiveLayer={noop}
      onToggleVisible={noop}
      onToggleLocked={noop}
      onChangeColor={noop}
      onAddLayer={noop}
      onDeleteLayer={noop}
      onSelectLayerObjects={noop}
      onIsolateLayer={isolate ? noop : undefined}
    />,
  );
}

/** Every rendered `<svg>` carrying the given row-icon kind, in document order. */
function rowIconMarkup(html: string, kind: string): string[] {
  return html.match(new RegExp(`<svg[^>]*data-rhino-layer-row-icon="${kind}"[^>]*>[\\s\\S]*?</svg>`, "g")) ?? [];
}

const activeStates = (markup: string[], active: boolean): number =>
  markup.filter((svg) => svg.includes(`data-active="${active}"`)).length;

describe("RhinoLayerToolIcon", () => {
  it("renders all seven layer-tool icons as distinct SVGs with aria-hidden", () => {
    const markup = TOOL_KINDS.map((kind) => renderToStaticMarkup(<RhinoLayerToolIcon kind={kind} />));
    expect(new Set(markup).size).toBe(TOOL_KINDS.length);
    markup.forEach((svg, index) => {
      expect(svg).toContain(`data-rhino-layer-tool-icon="${TOOL_KINDS[index]}"`);
      expect(svg).toContain('aria-hidden="true"');
    });
  });

  it("wires those seven icons into the layer toolbar", () => {
    const toolbar = panelHtml().split('class="rhino-layer-tools"')[1].split("</div>")[0];
    for (const kind of TOOL_KINDS) {
      expect(toolbar).toContain(`data-rhino-layer-tool-icon="${kind}"`);
    }
  });
});

describe("RhinoLayerRowIcon", () => {
  it("draws distinct bulb and lock states for on and off", () => {
    const bulbOn = renderToStaticMarkup(<RhinoLayerRowIcon kind="bulb" active />);
    const bulbOff = renderToStaticMarkup(<RhinoLayerRowIcon kind="bulb" active={false} />);
    expect(bulbOn).toContain('data-active="true"');
    expect(bulbOff).toContain('data-active="false"');
    expect(bulbOn).not.toBe(bulbOff);

    const lockOn = renderToStaticMarkup(<RhinoLayerRowIcon kind="lock" active />);
    const lockOff = renderToStaticMarkup(<RhinoLayerRowIcon kind="lock" active={false} />);
    expect(lockOn).toContain('data-active="true"');
    expect(lockOff).toContain('data-active="false"');
    expect(lockOn).not.toBe(lockOff);
  });

  it("reflects each layer's own visibility and lock state in its row", () => {
    const shown = panelHtml({ visible: true, locked: false });
    const hidden = panelHtml({ visible: false, locked: true });

    // The column header is always lit; only the row follows the layer, so the
    // sole inactive bulb appears exactly when the layer is hidden...
    expect(activeStates(rowIconMarkup(shown, "bulb"), false)).toBe(0);
    expect(activeStates(rowIconMarkup(hidden, "bulb"), false)).toBe(1);
    // ...and the sole inactive lock appears exactly when the layer is unlocked.
    expect(activeStates(rowIconMarkup(shown, "lock"), false)).toBe(1);
    expect(activeStates(rowIconMarkup(hidden, "lock"), false)).toBe(0);
  });
});

describe("RhinoLayerPanel icons", () => {
  it("renders no raw emoji in the search bar, column header, or rows", () => {
    const html = panelHtml({ locked: true }) + panelHtml({ locked: false }, true);
    for (const emoji of FORBIDDEN_EMOJI) expect(html).not.toContain(emoji);
    for (const kind of ["search", "bulb", "lock", "check", "isolate"]) {
      expect(html).toContain(`data-rhino-layer-row-icon="${kind}"`);
    }
  });

  it("gives the layer name column a readable width and uses the shared font tokens", () => {
    const html = panelHtml();
    // 12px active check · layer name (≥56px, grows) · count · visibility · [isolate] · lock · color · material
    expect(html).toContain("grid-template-columns:12px minmax(56px, 1fr) 20px");
    expect(html).toContain("font-size:var(--ui-fs-body, 11px)");
    expect(html).toContain("font-size:var(--ui-fs-meta, 10px)");
  });
});
