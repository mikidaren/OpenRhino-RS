import { expect,it } from "vitest";
import { rhinoFaceEditOwner } from "./faceEditOwner";

const a={meshId:"A",kind:"face"}, b={meshId:"B",kind:"face"};
const exact={shellId:"A",archive:{version:"canonical"}};
const mixed={scope:"mixed",get:(id:string)=>id==="A"?exact:undefined};
it("routes an independent ordinary mesh exactly as before",()=>{
  expect(rhinoFaceEditOwner(b,null)).toBe("ordinary");
});
it("routes exact A and ordinary B differently in the same mixed registry",()=>{
  expect(rhinoFaceEditOwner(a,mixed)).toBe("canonical");
  expect(rhinoFaceEditOwner(b,mixed)).toBe("ordinary");
});
it("preserves the existing exact-only owner and the guarded legacy exact family",()=>{
  expect(rhinoFaceEditOwner(a,{...mixed,scope:"exclusive"})).toBe("canonical");
  expect(rhinoFaceEditOwner(b,{...mixed,scope:"exclusive"})).toBe("ineligible");
  expect(rhinoFaceEditOwner(a,{get:()=>({...exact,archive:{version:4}})})).toBe("legacy-exact");
});
it("never routes an invalid or conflicting face projection to the legacy mesh tool",()=>{
  expect(rhinoFaceEditOwner(null,mixed)).toBe("no-face");
  expect(rhinoFaceEditOwner({...b,kind:"edge"},mixed)).toBe("no-face");
  expect(rhinoFaceEditOwner({...b,controlComponent:{}},mixed)).toBe("no-face");
  expect(rhinoFaceEditOwner(b,{scope:"mixed",get:()=>exact})).toBe("ineligible");
});
