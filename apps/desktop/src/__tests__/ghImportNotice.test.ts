import { expect, it } from "vitest";
import { parseGhxString } from "../core/blueprint/ghImport";
import { ghImportNotice } from "../core/blueprint/ghImportNotice";

function sample(name: string) {
  return parseGhxString(`<Archive><DefinitionObjects><Object><Container>
    <Item name="InstanceGuid">11111111-1111-1111-1111-111111111111</Item>
    <Item name="Name">${name}</Item>
  </Container></Object></DefinitionObjects></Archive>`);
}

it("names preserved components without claiming their evaluation", () => {
  const r = sample("FacadeSolver");
  expect(ghImportNotice(r, false)).toContain("Partial import: 1 unmapped, not evaluated (FacadeSolver)");
  expect(ghImportNotice(r, true)).toContain("部分导入：1 个组件仅保留，不参与计算 (FacadeSolver)");
});

it("reports an unresolved profile separately from skipped wires", () => {
  const r = sample("Curve");
  expect(ghImportNotice(r, false)).toBe("Partial import: 1 empty curve parameter(s)");
  r.warnings.push("Skipped Grasshopper wire: unresolved source", "Skipped Grasshopper self-wire on node 'a'.");
  expect(ghImportNotice(r, true)).toContain("跳过 2 条连线");
});

it("does not flag a supported Box as partial", () => {
  expect(ghImportNotice(sample("Box"), false)).toBeNull();
});
