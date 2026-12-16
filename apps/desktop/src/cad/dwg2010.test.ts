import { expect, it, vi } from "vitest";
import { readCadSource } from "./readCadSource";
import { convertDwg2010 } from "./dwg2010";

const bytes=()=>new TextEncoder().encode("AC1024".padEnd(256)).buffer;
const dxf=[0,"SECTION",2,"HEADER",9,"$ACADVER",1,"AC1024",9,"$INSUNITS",70,0,0,"ENDSEC",
  0,"SECTION",2,"CLASSES",0,"CLASS",1,"TCH_WINDOW",0,"ENDSEC",
  0,"SECTION",2,"BLOCKS",0,"BLOCK",2,"REF",0,"ACAD_PROXY_ENTITY",8,"WINDOW",0,"ENDBLK",0,"ENDSEC",
  0,"SECTION",2,"ENTITIES",0,"LINE",8,"01-PLAN",10,0,20,0,11,6000,21,0,
  0,"LINE",8,"立面",10,0,20,0,11,6000,21,0,
  0,"LINE",8,"剖面",10,0,20,0,11,6000,21,0,
  0,"ACAD_PROXY_ENTITY",8,"WINDOW",0,"ENDSEC",0,"EOF"].join("\n");
function mock(error:number, output=dxf){
  return {wasmInstance:{FS:{writeFile:vi.fn(),unlink:vi.fn()},dwg_read_file:()=>({error,data:1}),dwg_free:vi.fn()},
    dwg_write_dxf:vi.fn(()=>new TextEncoder().encode(output))};
}
it("keeps a separate opt-in and a one-use lease for the 2010 payload",async()=>{
  const src=await readCadSource(new File([bytes()],"a.dwg"));
  const opts={versionCode:"AC1024",pilot:true,current:()=>true};
  expect(await src.readDwgPayload(opts)).toBeNull();
  expect(await src.readDwgPayload({...opts,partial2010:true,current:()=>false})).toBeNull();
  expect(await src.readDwgPayload({...opts,partial2010:true})).toBe(src.initial);
  expect(await src.readDwgPayload({...opts,partial2010:true})).toBeNull();
});
it("retains ordinary geometry, missing units and unread proxy counts after an unknown-class warning",()=>{
  const reader=mock(4);
  const doc=convertDwg2010(reader,bytes());
  expect(doc.insunits).toBe(0);
  expect(doc.entities.map(e=>e.kind)).toEqual(["LINE","LINE","LINE"]);
  expect(doc.unreadModelRecords?.types).toEqual([{kind:"ACAD_PROXY_ENTITY",count:1}]);
  expect(reader.wasmInstance.dwg_free).toHaveBeenCalledWith(1);
  expect(reader.wasmInstance.FS.unlink).toHaveBeenCalledOnce();
});
it("does not silently downgrade CRC, malformed, incomplete or empty source",()=>{
  for(const code of [1,2,5,8,256,8192]){
    const reader=mock(code);
    expect(()=>convertDwg2010(reader,bytes())).toThrow();
    expect(reader.dwg_write_dxf).not.toHaveBeenCalled();
  }
  for(const invalid of [dxf.slice(0,-3),dxf.replace("AC1024","AC1032"),dxf.replace(/LINE/g,"OTHER"),""]){
    expect(()=>convertDwg2010(mock(0,invalid),bytes())).toThrow();
  }
});

it("reports named drawing-view candidates and custom classes without certifying heights",()=>{
  const doc=convertDwg2010(mock(4),bytes());
  expect(doc.dwgSource).toEqual({readIssue:"unhandled-class",customClasses:["TCH_WINDOW"],
    proxyRecords:{model:1,blocks:1},viewLayerHints:{plan:["01-PLAN"],elevation:["立面"],section:["剖面"]},
    blockPolicy:"flatten-on-commit"});
});
