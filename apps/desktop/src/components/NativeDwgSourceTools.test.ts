import {describe,it,expect} from "vitest";
import {editableDwgProject,hasUnsupportedTianZheng,type DwgEditableCopy} from "./NativeDwgSourceTools";
import {decodeKernelSessionProjectV2} from "../app/kernelSessionProjectHostV2";
const attachment={id:"fixture",name:"drawing.dwg",kind:"dwg",sha256:"a".repeat(64)};
const receipt:DwgEditableCopy={schema:"tomoai.dwg-editable-layer-copy/1",attachment_id:attachment.id,source_sha256:attachment.sha256,source_layer:"walls",source_units:"Unitless",resolved_units:"Millimeters",revision:1,checkpoint:"opaque verified native checkpoint",imported:302,selected_omitted:4,source_unchanged:true,project_writes:0,provider_calls:0,whole_file_imported:false};
describe("editable reference copy packaging",()=>{
 it("asks for a standard CAD copy only when actual unsupported TianZheng classes are identified",()=>{
   expect(hasUnsupportedTianZheng(["Skipped 2 unsupported/proxy DWG object(s) (TCH_DIMENSION2×1, TCH_ELEVATION×1)."])).toBe(true);
   expect(hasUnsupportedTianZheng(["Skipped 1 unsupported/proxy DWG object(s) (505×1)."])).toBe(false);
   expect(hasUnsupportedTianZheng([])).toBe(false);
 });
 it("packages verified receipt as a separate native project",()=>{
   const text=editableDwgProject(receipt,attachment,"walls",302);
   const parsed=decodeKernelSessionProjectV2(text);expect(parsed.kind).toBe("session");
   if(parsed.kind==="session"){expect(parsed.archive.kernelCheckpoint).toBe(receipt.checkpoint);expect(parsed.archive.kernelRevision).toBe(1);}
   expect(()=>editableDwgProject({...receipt,imported:301},attachment,"walls",302)).toThrow();
 });
});
