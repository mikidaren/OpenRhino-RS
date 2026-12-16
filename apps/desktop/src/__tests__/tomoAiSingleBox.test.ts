import {expect,it} from "vitest";
import {planTomoAiLocal,type TomoSkill} from "../ai/tomoAiEngine";
import {generateTomoAIScript} from "../components/TomoAIPanel";

it.each([
  ["Create one simple box: width 4.125 m, depth 2750 mm, height 190 cm."],
  ["创建一个长方体，宽4.125米，进深2750毫米，高190厘米"],
  ["Draw a box 4.125 × 2.75 × 1.9 m"],
  ["做一个盒子 4.125米×2750毫米×190厘米"],
])("keeps exact mixed-unit dimensions in one native Box command: %s",prompt=>{
  const plan=planTomoAiLocal(prompt);
  expect(plan.commands).toEqual(["Box Width=4.125 Depth=2.75 Height=1.9"]);
  expect(plan.providerUsed).toBe("local");
  expect(generateTomoAIScript(prompt)).toEqual(plan.commands);
});

it.each([
  "Create a simple box",
  "Create one box width 4.125 m height 1.9 m",
  "Create a box 4 × 3 × 2",
  "创建一个长方体，宽4米，深3米，高-2米",
  "Create a box width 4 m depth 3 m height 2 m height 4 m",
  "Create a box width 4 yd depth 3 m height 2 m",
])("doesn't create guessed geometry in either local entry: %s",prompt=>{
  const plan=planTomoAiLocal(prompt);
  expect(plan.commands).toEqual([]);
  expect(plan.needsBoxDimensions).toBe(true);
  expect(plan.summary).toMatch(/width|宽/);
  expect(generateTomoAIScript(prompt)).toEqual([]);
});

it("keeps explicit dimensions authoritative over a substring trigger and supports exact skills",()=>{
  const plan=planTomoAiLocal("Create a box and also add a sphere");
  expect(plan.commands.filter(c=>/^Box\b/.test(c))).toEqual([]);
  expect(plan.needsBoxDimensions).toBeUndefined();
  expect(planTomoAiLocal("build a six-floor twisted tower").skillId).toBe("twisted-tower");
  const custom={id:"special",name:"test box",titleEn:"My box workflow",titleZh:"盒子",category:"custom",
    descriptionEn:"Local template",descriptionZh:"",triggers:["simple box"],commands:["Rectangle 4 5"],instructions:"",source:"imported"} as TomoSkill;
  expect(planTomoAiLocal("Create one simple box width 4 m depth 3 m height 2 m",[custom]).commands)
    .toEqual(["Box Width=4 Depth=3 Height=2"]);
  expect(planTomoAiLocal("special",[custom]).commands).toEqual(["Rectangle 4 5"]);
});
