import type { LeftToolbarItem } from "../rhino/leftToolbarCatalogTypes";
import { leftToolbarGlyphGeometry } from "../rhino/leftToolbarGlyphRecipes";

type GlyphFamily = "curve" | "curve-edit" | "surface" | "solid" | "subd" | "mesh";

interface FamilyPalette {
  model: string;
  guide: string;
  pick: string;
  change: string;
  cut: string;
  surfaceFill: string;
}

const PALETTES: Readonly<Record<GlyphFamily, FamilyPalette>> = {
  curve: {
    model: "#eef3fa",
    guide: "#7d92ab",
    pick: "#ffd166",
    change: "#6ee7a8",
    cut: "#ff7b72",
    surfaceFill: "none",
  },
  "curve-edit": {
    model: "#e8f1fb",
    guide: "#7d92ab",
    pick: "#ffd166",
    change: "#58c4ff",
    cut: "#ff7b72",
    surfaceFill: "none",
  },
  surface: {
    model: "#6ec0ff",
    guide: "#8ca3bd",
    pick: "#ffd166",
    change: "#6ee7a8",
    cut: "#ff7b72",
    surfaceFill: "rgba(79, 168, 240, 0.28)",
  },
  solid: {
    model: "#66bcff",
    guide: "#8ca3bd",
    pick: "#ffd166",
    change: "#6ee7a8",
    cut: "#ff7b72",
    surfaceFill: "rgba(79, 168, 240, 0.36)",
  },
  subd: {
    model: "#38d9d9",
    guide: "#8ee8e8",
    pick: "#ffd166",
    change: "#7ee3a2",
    cut: "#ff7b72",
    surfaceFill: "rgba(44, 199, 199, 0.30)",
  },
  mesh: {
    model: "#c678e8",
    guide: "#9d83b5",
    pick: "#ffd166",
    change: "#6ee7a8",
    cut: "#ff7b72",
    surfaceFill: "rgba(185, 103, 214, 0.28)",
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

/** Decorative Rhino 9 multi-tone CAD diagrams. The owning button keeps the
 *  localized name, planned styling, and dispatch identity. Preserves the exact
 *  <path> list from leftToolbarGlyphGeometry so Chromium proofs stay exact. */
export function RhinoLeftToolGlyph({
  group,
  item,
}: {
  group: string;
  item?: Pick<LeftToolbarItem, "row" | "col">;
}) {
  const family = glyphFamilyForGroup(group);
  const palette = PALETTES[family];
  const shadeClosedModel = palette.surfaceFill !== "none";
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 24 24"
      width="20"
      height="20"
      aria-hidden="true"
      focusable="false"
      data-rhino-tool-glyph
      data-rhino-glyph-family={family}
    >
      {leftToolbarGlyphGeometry(group, item).map(({ d, tone, dash, fill }, i) => {
        const isClosedModel = shadeClosedModel && tone === "model" && !fill && /[Zz]/.test(d);
        return (
          <path
            key={i}
            d={d}
            stroke={palette[tone]}
            strokeWidth={fill ? 0.5 : tone === "guide" ? 1.2 : 1.65}
            strokeLinecap="round"
            strokeLinejoin="round"
            strokeDasharray={dash ? "2.1 1.8" : undefined}
            fill={fill ? palette[tone] : isClosedModel ? palette.surfaceFill : "none"}
          />
        );
      })}
    </svg>
  );
}
