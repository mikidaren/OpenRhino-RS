import { describe, expect, it } from "vitest";
import { planTomoAiLocal, type TomoSkill } from "../ai/tomoAiEngine";

describe("planTomoAiLocal", () => {
  it.each([
    ["请放大所选。", "ZoomSelected"],
    ["Zoom to selection", "ZoomSelected"],
    ["只显示选中", "Isolate"],
    ["isolate selection", "Isolate"],
    ["取消隔离", "Unisolate"],
    ["显示全部", "Show"],
    ["show all", "Show"],
    ["zoom extents", "ZoomExtents"],
    ["查看所选信息", "What"],
  ])("maps %j to a single native %s command", (prompt, expected) => {
    const { providerUsed, commands } = planTomoAiLocal(prompt);

    expect(providerUsed).toBe("local");
    expect(commands).toEqual([expected]);
  });

  it("does not replace a longer prompt with a lone view command", () => {
    const { providerUsed, commands } = planTomoAiLocal("create a tower and zoom to selection");

    expect(providerUsed).toBe("local");
    expect(commands).not.toEqual(["ZoomSelected"]);
  });

  it("lets an imported skill for 'show all' win when its trigger matches", () => {
    const importedSkill: TomoSkill = {
      id: "imported-show-all",
      name: "Imported Show All",
      titleEn: "Show All",
      titleZh: "显示全部",
      category: "custom",
      descriptionEn: "Imported show-all skill.",
      descriptionZh: "导入的显示全部技能。",
      triggers: ["show all"],
      commands: ["SelAll"],
      instructions: "",
      source: "imported",
    };

    const { providerUsed, commands, skillId } = planTomoAiLocal("show all", [importedSkill]);

    expect(providerUsed).toBe("local");
    expect(skillId).toBe(importedSkill.id);
    expect(commands).toEqual(["SelAll"]);
  });
});
