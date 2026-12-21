import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { leftToolbarGlyphGeometry } from "../rhino/leftToolbarGlyphRecipes";
import { iconForCommand, RIBBON_GROUPS } from "../rhino/toolbarConfig";
import { CadIcon, cadTool, type CadGlyph } from "./CadIcon";
import { RhinoLeftToolGlyph } from "./RhinoLeftToolGlyph";
import { StandardRibbon } from "./StandardRibbon";

function svgOf(markup: string): string {
  const svg = markup.match(/<svg[\s\S]*?<\/svg>/);
  expect(svg, markup).not.toBeNull();
  return svg![0];
}

function buttonOf(markup: string, command: string): string {
  const button = markup.match(new RegExp(`<button[^>]*data-command="${command}"[\\s\\S]*?</button>`));
  expect(button, command).not.toBeNull();
  return button![0];
}

describe("CadIcon multi-tone glyphs", () => {
  it("keeps the currentColor root and aria-hidden while children carry their own hex tones", () => {
    const tones = [
      ["line", "#ffd166"],
      ["sphereSolid", "#4fa8f0"],
      ["dxfExport", "#6ee7a8"],
      ["layers", "#e85d5d"],
    ] as const;
    for (const [glyph, tone] of tones) {
      const svg = renderToStaticMarkup(<CadIcon glyph={glyph} />);
      expect(svg, glyph).toContain('stroke="currentColor"');
      expect(svg, glyph).toContain('aria-hidden="true"');
      expect(svg, glyph).toContain(tone);
    }
  });

  it("preserves the tones through the cadTool wrapper used by toolbars", () => {
    const Tool = cadTool("booleanUnion");
    const svg = renderToStaticMarkup(<Tool size={16} />);
    expect(svg).toContain('stroke="currentColor"');
    expect(svg).toContain('aria-hidden="true"');
    expect(svg).toContain('width="16"');
    expect(svg).toMatch(/#[0-9a-f]{6}/i);
  });
});

describe("RhinoLeftToolGlyph families", () => {
  it("renders a 24px diagram with solid Rhino family shading across curves, curve edits, surfaces, solids and SubD", () => {
    const families = [
      ["circle", "curve"],
      ["curve-tools", "curve-edit"],
      ["surface-creation", "surface"],
      ["solid-creation", "solid"],
      ["subd-creation", "subd"],
    ] as const;
    const seen = new Set<string>();
    for (const [group, family] of families) {
      const item = { row: 1, col: 1 };
      const svg = renderToStaticMarkup(<RhinoLeftToolGlyph group={group} item={item} />);
      expect(svg, group).toContain('width="24"');
      expect(svg, group).toContain('height="24"');
      expect(svg, group).toContain('viewBox="0.8 0.8 22.4 22.4"');
      expect(svg, group).toContain(`data-rhino-glyph-family="${family}"`);
      if (group === "solid-creation") expect(svg).toContain('fill="#4fa8f0"');
      if (group === "subd-creation") expect(svg).toContain('fill="#2cc7c7"');
      seen.add(family);
      const paths = svg.match(/<path\b/g) ?? [];
      expect(paths.length, `${group} path geometry`).toBe(leftToolbarGlyphGeometry(group, item).length);
    }
    expect(seen.size).toBe(5);
  });

  it("maps every command across all 15 ribbon tabs to a multi-tone CadIcon (zero monochrome Lucide)", () => {
    const missing: string[] = [];
    for (const [tab, groups] of Object.entries(RIBBON_GROUPS)) {
      for (const group of groups) {
        for (const cmd of group.commands) {
          const Icon = iconForCommand(cmd);
          const svg = renderToStaticMarkup(<Icon size={16} />);
          if (!svg.includes('aria-hidden="true"') || !/#[0-9a-f]{6}/i.test(svg)) {
            missing.push(`${tab}/${group.label}/${cmd}`);
          }
        }
      }
    }
    expect(missing).toEqual([]);
  });
});

describe("iconForCommand bespoke routing", () => {
  it("routes every core toolbar command to its multi-tone glyph", () => {
    const routes: [CadGlyph, string[]][] = [
      ["newDoc", ["New"]], ["openFolder", ["Open"]], ["saveDisk", ["Save"]],
      ["blueprintGh", ["Grasshopper"]], ["buildRun", ["Build"]],
      ["dxfImport", ["ImportCAD"]], ["dxfExport", ["ExportDXF"]],
      ["hideEye", ["Hide", "HideSwap"]], ["showEye", ["Show", "ShowSelected", "Unisolate"]],
      ["lockPad", ["Lock", "LockSwap"]], ["unlockPad", ["Unlock", "UnlockSelected"]],
      ["optionsGear", ["Options"]], ["helpBadge", ["Help"]],
      ["circleTool", ["Circle", "Circle3Pt", "CircleDiameter"]],
      ["polygonTool", ["Polygon"]], ["interpCurve", ["InterpCrv"]],
      ["sphereSolid", ["Sphere", "NurbsSphere"]], ["cylinderSolid", ["Cylinder"]],
      ["coneSolid", ["Cone"]], ["torusSolid", ["Torus", "NurbsTorus"]],
      ["pipeSolid", ["Pipe", "Tube"]], ["loftSrf", ["Loft"]], ["revolveSrf", ["Revolve"]],
      ["sweepSrf", ["Sweep1", "Sweep2"]], ["shellSolid", ["Shell"]],
      ["booleanUnion", ["BooleanUnion"]], ["booleanDiff", ["BooleanDifference"]],
      ["booleanInter", ["BooleanIntersection"]], ["filletCrv", ["Fillet"]],
      ["chamferCrv", ["Chamfer"]], ["trimTool", ["Trim"]], ["joinTool", ["Join", "JoinCopy"]],
      ["explodeTool", ["Explode"]], ["copyTool", ["Copy"]], ["mirrorTool", ["Mirror"]],
      ["arrayLinear", ["ArrayLinear"]], ["arrayPolar", ["ArrayPolar"]],
      ["subdBox", ["SubDBox", "ToSubD"]], ["subdSphere", ["SubDSphere"]],
      ["subdCylinder", ["SubDCylinder"]], ["subdPlane", ["SubDPlane"]],
      ["meshGrid", ["ToMesh", "QuadRemesh"]], ["measureRuler", ["Distance"]],
      ["make2dTool", ["Make2D"]], ["sunTool", ["Sun"]], ["cameraRender", ["ViewCaptureToFile"]],
      ["pointsOn", ["PointsOn"]], ["pointsOff", ["PointsOff"]],
      ["cplaneAxis", ["AutoAlignCPlane", "AutoCPlane"]], ["deleteTrash", ["Delete"]],
      ["groupTool", ["Group", "Ungroup"]], ["blockTool", ["Block", "Insert"]],
      ["osnapMagnet", ["Osnap"]],
    ];
    for (const [glyph, commands] of routes) {
      const Glyph = cadTool(glyph);
      const expected = renderToStaticMarkup(<Glyph size={16} />);
      for (const command of commands) {
        const Icon = iconForCommand(command);
        expect(renderToStaticMarkup(<Icon size={16} />), command).toBe(expected);
      }
    }
  });
});

describe("StandardRibbon bespoke icons", () => {
  it("renders the multi-tone toolbar icons inside accessible buttons", () => {
    const html = renderToStaticMarkup(<StandardRibbon lang="en" run={() => {}} />);
    const expected = [
      ["Open", "Open", "#f0be4a"],
      ["Save", "Save", "#4f93e6"],
      ["Grasshopper", "Canvas", "#3ba552"],
      ["Build", "Build", "#51cf66"],
      ["ImportCAD", "Import DXF", "#6ec0ff"],
      ["ExportDXF", "DXF: selection first", "#6ee7a8"],
    ] as const;
    const icons = new Set<string>();
    for (const [command, label, tone] of expected) {
      const button = buttonOf(html, command);
      expect(button, command).toContain('type="button"');
      const svg = svgOf(button);
      expect(svg, command).toContain('aria-hidden="true"');
      expect(svg, command).toContain(tone);
      expect(button.replace(/<[^>]+>/g, "").trim(), command).toBe(label);
      icons.add(svg);
    }
    expect(icons.size).toBe(expected.length);
  });
});
