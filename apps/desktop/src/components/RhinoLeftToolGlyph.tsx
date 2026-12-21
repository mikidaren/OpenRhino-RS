import type { LeftToolbarItem } from "../rhino/leftToolbarCatalogTypes";
import { leftToolbarGlyphGeometry } from "../rhino/leftToolbarGlyphRecipes";

type GlyphFamily = "curve" | "curve-edit" | "surface" | "solid" | "subd" | "mesh";

interface FamilyPalette {
  model: string;
  guide: string;
  pick: string;
  change: string;
  cut: string;
  solidFill: string | null;
  solidOpacity: number;
  creaseStroke: string;
  rimStroke: string;
  pickHalo?: string;
}

const PALETTES: Readonly<Record<GlyphFamily, FamilyPalette>> = {
  curve: {
    model: "#f2f6fc",
    guide: "#8ca0b8",
    pick: "#ffe066",
    change: "#74f2b0",
    cut: "#ff726b",
    solidFill: null,
    solidOpacity: 1,
    creaseStroke: "#f2f6fc",
    rimStroke: "#f2f6fc",
  },
  "curve-edit": {
    model: "#edf3fc",
    guide: "#8ca0b8",
    pick: "#ffe066",
    change: "#64ccff",
    cut: "#ff726b",
    solidFill: null,
    solidOpacity: 1,
    creaseStroke: "#edf3fc",
    rimStroke: "#edf3fc",
  },
  surface: {
    model: "#69c0ff",
    guide: "#b8cde3",
    pick: "#ffe066",
    change: "#80f7b8",
    cut: "#ff6b6b",
    solidFill: "#4fa8f0",
    solidOpacity: 0.92,
    creaseStroke: "#193857",
    rimStroke: "#d6eeff",
    pickHalo: "#162b42",
  },
  solid: {
    model: "#66bcff",
    guide: "#bcd2e8",
    pick: "#ffe066",
    change: "#80f7b8",
    cut: "#ff6b6b",
    solidFill: "#4fa8f0",
    solidOpacity: 0.94,
    creaseStroke: "#183554",
    rimStroke: "#d8efff",
    pickHalo: "#162b42",
  },
  subd: {
    model: "#3ce0e0",
    guide: "#b5ffff",
    pick: "#ffe066",
    change: "#80f7b8",
    cut: "#ff6b6b",
    solidFill: "#2cc7c7",
    solidOpacity: 0.92,
    creaseStroke: "#104e4e",
    rimStroke: "#ccffff",
    pickHalo: "#0f3d3d",
  },
  mesh: {
    model: "#c678e8",
    guide: "#d5b8e8",
    pick: "#ffe066",
    change: "#80f7b8",
    cut: "#ff6b6b",
    solidFill: "#b459d1",
    solidOpacity: 0.88,
    creaseStroke: "#3a194a",
    rimStroke: "#e8c6f5",
    pickHalo: "#2e123b",
  },
};

function glyphFamilyForGroup(group: string): GlyphFamily {
  if (group === "curve-tools") return "curve-edit";
  if (group.startsWith("surface")) return "surface";
  if (group.startsWith("solid")) return "solid";
  if (group.startsWith("subd")) return "subd";
  if (group.startsWith("mesh")) return "mesh";
  return "curve";
}

/** Decorative Rhino 9 multi-tone CAD diagrams (24×24 inside 34×34 slots)
 *  with solid family shading and crisp separated 3D creases matching v3.
 *  Preserves the exact <path> sequence from leftToolbarGlyphGeometry. */
export function RhinoLeftToolGlyph({
  group,
  item,
}: {
  group: string;
  item?: Pick<LeftToolbarItem, "row" | "col">;
}) {
  const family = glyphFamilyForGroup(group);
  const palette = PALETTES[family];
  const strokes = leftToolbarGlyphGeometry(group, item);
  const hasSolidSibling = Boolean(
    palette.solidFill && strokes.some((s) => s.tone === "model" && !s.fill && /[Zz]/.test(s.d)),
  );
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0.8 0.8 22.4 22.4"
      width="24"
      height="24"
      aria-hidden="true"
      focusable="false"
      data-rhino-tool-glyph
      data-rhino-glyph-family={family}
    >
      {strokes.map(({ d, tone, dash, fill }, i) => {
        const isClosedModel = Boolean(palette.solidFill && tone === "model" && !fill && /[Zz]/.test(d));
        const isCreaseLine = Boolean(hasSolidSibling && tone === "model" && !isClosedModel && !fill);
        const hasInternalEdges = isClosedModel && /Z\s*M/i.test(d);
        const strokeColor = isClosedModel
          ? (hasInternalEdges ? palette.creaseStroke : palette.rimStroke)
          : isCreaseLine
            ? palette.creaseStroke
            : fill && palette.pickHalo
              ? palette.pickHalo
              : family === "subd" && tone === "guide" && hasSolidSibling
                ? "#115555"
                : palette[tone];
        const fillColor = fill
          ? palette[tone]
          : isClosedModel && palette.solidFill
            ? palette.solidFill
            : "none";
        const strokeWidth = fill
          ? (palette.pickHalo ? 0.7 : 0.5)
          : isClosedModel
            ? 1.25
            : isCreaseLine
              ? 1.35
              : tone === "guide"
                ? 1.25
                : 1.9;
        return (
          <path
            key={i}
            d={d}
            stroke={strokeColor}
            strokeWidth={strokeWidth}
            strokeLinecap="round"
            strokeLinejoin="round"
            strokeDasharray={dash ? "2.1 1.8" : undefined}
            fill={fillColor}
            fillOpacity={isClosedModel ? palette.solidOpacity : undefined}
          />
        );
      })}
    </svg>
  );
}
