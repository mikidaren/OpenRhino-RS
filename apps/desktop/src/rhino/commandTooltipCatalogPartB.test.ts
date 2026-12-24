import {describe, expect, it} from "vitest";
import {RHINO_COMMAND_CATALOG, rhinoCommandCatalog} from "./commands";
import {commandTooltipCatalogPartB} from "./commandTooltipCatalogPartB";

const get = (command: string) => commandTooltipCatalogPartB.find(row => row.command === command)!;
describe("Rhino tooltip catalog M–Z", () => {
  it("covers the M–Z P0 roadmap with real canonical names, aliases and categories", () => {
    const roadmap = ["Make2D", "Mirror", "Move", "Offset", "Osnap", "Plane", "PlanarSrf",
      "Polygon", "Polyline", "PushPull", "Rectangle", "Revolve", "Rotate", "Rotate3D",
      "Scale", "Scale1D", "Scale2D", "SetPt", "Shell", "Show", "Sphere", "Split", "SrfPt",
      "Sweep1", "Sweep2", "Trim", "Ungroup", "Unlock", "ZoomExtents", "ZoomSelected"];
    const registry = new Map([
      ...rhinoCommandCatalog({ authority: "exactV2" }).map(spec => [spec.name, spec] as const),
      ...RHINO_COMMAND_CATALOG.map(spec => [spec.name, spec] as const),
    ]);
    const names = commandTooltipCatalogPartB.map(row => row.command.toLowerCase());
    expect(new Set(names).size).toBe(names.length);
    expect(commandTooltipCatalogPartB.filter(row => row.tier === "P0").map(row => row.command).sort()).toEqual(roadmap.sort());
    expect(commandTooltipCatalogPartB.filter(row => row.tier === "P1").length).toBeGreaterThan(20);
    for (const row of commandTooltipCatalogPartB) {
      expect(row.command).toMatch(/^[m-z]/i);
      const spec = registry.get(row.command);
      expect(spec,row.command).toBeDefined();
      expect(row.aliases,row.command).toEqual(spec!.aliases);
      expect(row.category,row.command).toEqual(spec!.category);
    }
  });

  it("keeps both localized paragraphs and imperative steps short", () => {
    const enAction = /^(Select|Pick|Click|Choose|Type|Drag|Press|Set|Confirm|Check|Run|Save|Enable|Move|Finish|Specify|Adjust|Open|Activate|Read|Hold)\b/;
    const zhAction = /^(选|先选|点|按|输入|设|检查|确认|运行|保存|将|沿|完成|结束|拖|勾|开|打开|悬|激活|查看|依次|调整|指定)/;
    for (const row of commandTooltipCatalogPartB) {
      for (const lang of ["zh", "en"] as const) {
        const body = row[lang], lines = [body.definition, body.uses, ...body.steps];
        expect(body.steps.length,row.command).toBeGreaterThanOrEqual(2);
        expect(body.steps.length,row.command).toBeLessThanOrEqual(4);
        for (const line of lines) {
          expect(line.trim(),row.command).toBeTruthy();
          const length = lang === "zh" ? (line.match(/\p{Script=Han}/gu)??[]).length : line.trim().split(/\s+/).length;
          expect(length,`${row.command}: ${line}`).toBeLessThanOrEqual(lang === "zh" ? 20 : 18);
          expect(line).not.toMatch(/\(Planned\)|规划中|已启用/i);
        }
        for (const step of body.steps) expect(step,row.command).toMatch(lang === "zh" ? zhAction : enAction);
      }
    }
  });

  it("keeps cutters first for Trim, targets first for Split, and a reference before Scale1D landing", () => {
    expect(get("Trim").en.steps).toEqual(["Select the cutters.", "Press Enter to confirm the cutters.",
      "Pick the parts to remove.", "Press Enter to finish."]);
    expect(get("Split").en.steps).toEqual(["Select the objects to split first.",
      "Press Enter to confirm the targets.", "Select cutters and press Enter."]);
    expect(get("Scale1D").zh.steps.map(step => step.match(/基准点|参考点|目标点/)?.[0]).slice(1))
      .toEqual(["基准点","参考点","目标点"]);
    expect(get("PushPull").en.steps[0]).toBe("Pick a solid face.");
    expect(get("Offset").en.steps.slice(-1)[0]).toBe("Pick the offset side.");
  });
});
