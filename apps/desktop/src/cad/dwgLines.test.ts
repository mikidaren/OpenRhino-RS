import {afterEach, beforeEach, expect, it, vi} from "vitest";
import {previewDwgLines} from "./dwgLines";
import {convertDwgLines,type LocalConverter} from "./dwgLineCheck";

const input=()=>new TextEncoder().encode("AC1032".padEnd(256)).buffer;
class Job {
  static last:Job;
  constructor(){Job.last=this;}
  onmessage?: (event:{data:unknown})=>void;
  respond(data:unknown){this.onmessage?.({data});}
  postMessage=vi.fn((buffer:ArrayBuffer, transfer:Transferable[])=>structuredClone(buffer,{transfer}));
  terminate=vi.fn();
}
beforeEach(()=>{
  vi.stubEnv("VITE_COMMUNITY_DWG_LINES","1");
  vi.stubGlobal("Worker",Job);
});
afterEach(()=>{vi.unstubAllEnvs();vi.unstubAllGlobals();vi.useRealTimers();});

it("does not create a worker or transfer the file when disabled or pre-aborted",async()=>{
  const make=vi.fn();
  vi.stubGlobal("Worker",make);
  const file=input(),c=new AbortController();
  c.abort();
  await expect(previewDwgLines(file,c.signal)).rejects.toMatchObject({name:"AbortError"});
  vi.stubEnv("VITE_COMMUNITY_DWG_LINES",undefined);
  await expect(previewDwgLines(file,new AbortController().signal)).rejects.toThrow(/disabled/);
  expect(make).not.toHaveBeenCalled();
  expect(file.byteLength).toBe(256);
});

it("one worker, no bytes before ready, no late publish or fallback after abort or timeout",async()=>{
  vi.useFakeTimers();
  const file=input(),c=new AbortController();
  const pending=previewDwgLines(file,c.signal);
  const worker=Job.last;
  await expect(previewDwgLines(input(),c.signal)).rejects.toThrow(/busy/);
  expect(worker.postMessage).not.toHaveBeenCalled();
  worker.respond({ready:true});
  expect(file.byteLength).toBe(0);
  c.abort();
  worker.respond({doc:{blocks:{},entities:[{}]}});
  await expect(pending).rejects.toMatchObject({name:"AbortError"});
  expect(worker.terminate).toHaveBeenCalledOnce();
  const slow=previewDwgLines(input(),new AbortController().signal);
  vi.advanceTimersByTime(30000);
  await expect(slow).rejects.toThrow(/timed out/);
  expect(Job.last.terminate).toHaveBeenCalledOnce();
  expect(vi.getTimerCount()).toBe(0);
});

it("returns only a parsed preview, not an edit",async()=>{
  const result=previewDwgLines(input(),new AbortController().signal);
  Job.last.respond({ready:true});
  Job.last.respond({doc:{blocks:{},entities:[{kind:"LINE"}]}});
  expect(Object.getPrototypeOf((await result).blocks)).toBeNull();
  expect(Job.last.terminate).toHaveBeenCalledOnce();
});

const dxf=["SECTION",2,"HEADER",9,"$ACADVER",1,"AC1032",9,"$INSUNITS",70,4,0,"ENDSEC",
  0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",0,"LAYER",2,"AXIS",70,0,62,1,0,"ENDTAB",0,"ENDSEC",
  0,"SECTION",2,"ENTITIES",0,"LINE",8,"AXIS",10,0,20,0,11,6000,21,0,0,"ENDSEC",0,"EOF"];
function converter() {
  const zero={x:0,y:0,z:0};
  const entity={type:"LINE",layer:"AXIS",isVisible:true,flag:0,startPoint:zero,endPoint:{...zero,x:6000},
    extrusionDirection:{...zero,z:1}};
  const data:ReturnType<LocalConverter["convertEx"]>={
    stats:{unknownEntityCount:0,invalidMeshCount:0},
    database:{header:{INSUNITS:4},entities:[entity],
      tables:{LAYER:{entries:[{name:"AXIS",off:false,frozen:false,locked:false}]}}},
  };
  const reader:LocalConverter={
    wasmInstance:{FS:{writeFile:vi.fn(),unlink:vi.fn()},dwg_read_file:()=>({error:0,data:1}),dwg_free:vi.fn()},
    convertEx:()=>data,dwg_write_dxf:()=>new TextEncoder().encode([0,...dxf].join("\n")),
  };
  return {reader,data,entity};
}

it("accepts a matching source and converted line",()=>{
  const {reader}=converter();
  expect(convertDwgLines(reader,input()).entities[0].end).toEqual([6000,0,0]);
  expect(reader.wasmInstance.dwg_free).toHaveBeenCalledWith(1);
});

it.each(["warning","unknown","empty","mixed","zero-unit","layer","point","missing","no-dxf","paper"])(
  "rejects %s instead of silently yielding partial geometry",mode=>{
    const {reader,data,entity}=converter();
    if(mode==="warning") reader.wasmInstance.dwg_read_file=()=>({data:1,error:1});
    if(mode==="unknown") data.stats.unknownEntityCount++;
    if(mode==="empty") data.database.entities=[];
    if(mode==="mixed") data.database.entities.push({...entity,type:"XLINE"});
    if(mode==="zero-unit") data.database.header.INSUNITS=0;
    if(mode==="layer") data.database.tables.LAYER.entries[0].off=true;
    if(mode==="point") entity.endPoint.x+=.001;
    if(mode==="missing") data.database.entities.push(entity);
    if(mode==="no-dxf") reader.dwg_write_dxf=()=>null;
    if(mode==="paper") data.database.entities[0].isInPaperSpace=true;
    expect(()=>convertDwgLines(reader,input())).toThrow();
  });
