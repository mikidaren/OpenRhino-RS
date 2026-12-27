import {afterEach,describe,expect,it,vi} from "vitest";
import {readFileSync,writeFileSync,mkdtempSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {saveNativeTakeoffReport} from "./exactTakeoffExportV2";
import {runRawProjectCommand} from "./commands/dispatch/runRawProjectCommand";

const n={method:"not_applicable"};
const report={
  schema:"tomo.quantities/1",documentId:"saved-doc",revision:4,rootCount:1,leafCount:1,
  rows:[{id:"body1",rootId:"body1",kind:"body",name:"建筑体",objectId:"obj1",instancePath:[],layer:null,material:null,definition:null,
    metrics:{areaM2:{method:"analytic_numeric",value:2},volumeM3:{method:"analytic_numeric",value:0.5},lengthM:n,perimeterM:n,centroidM:[0,0,0]}}],
  groups:[],skipped:[],
};
afterEach(()=>vi.unstubAllGlobals());
describe("native takeoff export",()=>{
  it.each(["csv","json"])("writes and rereads the user-selected %s file",async format=>{
    const dir=mkdtempSync(join(tmpdir(),"tomo-quantity-test-"));
    const name="工程量."+format,path=join(dir,name);
    let staged=new Uint8Array();
    vi.stubGlobal("navigator",{userActivation:{isActive:true}});
    vi.stubGlobal("window",{__TAURI_INTERNALS__:{},isSecureContext:true,
      showSaveFilePicker:async()=>({name,createWritable:async()=>({
        write:async(blob)=>{staged=new Uint8Array(await blob.arrayBuffer());},
        close:async()=>{writeFileSync(path,staged);},abort:async()=>{},
      }),getFile:async()=>new Blob([readFileSync(path)])})});
    try{
      const result=await saveNativeTakeoffReport(report,"cm",format,"en");
      expect(result).toEqual({ok:true,filename:name,delivery:"savedVerified"});
      const bytes=readFileSync(path);
      if(format==="csv"){
        expect([...bytes.slice(0,3)]).toEqual([239,187,191]);
        expect(bytes.toString("utf8")).toContain("500000");
        expect(bytes.toString("utf8")).toContain("建筑体");
      }else{
        expect(JSON.parse(bytes.toString("utf8")).rows[0].metrics.volume.value).toBe(500000);
      }
    }finally{rmSync(dir,{recursive:true,force:true});}
  });
  it.each(["exporttakeoffcsv","quantitytakeoff","schedulecsv"])("routes %s to native report before reading legacy meshes",token=>{
    let opened=0;
    const ports={onExactTakeoff:()=>{opened++;return true;},log:()=>{},
      sceneMeshesRef:{get current(){throw Error("legacy mesh read");}},
    };
    expect(runRawProjectCommand(ports,token,token)).toBeUndefined();
    expect(opened).toBe(1);
  });
});
