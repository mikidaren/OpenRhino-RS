import {describe,expect,it,vi} from "vitest";
import {createDesktopRecoveryStorage,recoveryError,type RecoveryHeader,type LocalAutosaveRecord,type RecoveryStorage} from "./localRecoveryStorage";
const name="Native recovered board";
const key=(time:number)=>((BigInt(time)*1_000_000n).toString(16).padStart(32,"0"));
function fixture(){
  const rows=new Map<string,LocalAutosaveRecord>(),listed:RecoveryHeader[]=[];let generation=10000;
  const invoke=vi.fn(async(command:string,args?:Record<string,unknown>)=>{
    if(command==="project_autosave_snapshot"){
      const document=args!.documentJson as string,projectId=args!.projectId as string,snapshotId=key(++generation);
      const row={projectId,snapshotId,bytes:new Blob([document]).size};rows.set(snapshotId,{projectId,text:document,savedAt:generation});
      listed.push({...row,source:"native",name,savedAt:generation});return row;
    }
    if(command==="project_recovery_scan")return {candidates:listed,findings:[{code:"damaged_snapshot",detail:"Previous snapshot is damaged."}]};
    if(command==="project_recovery_read")return rows.get(args!.snapshotId as string)?.text;
    throw Error("Unexpected command");
  });
  const cache:RecoveryStorage={read:vi.fn(async()=>({text:"full project",savedAt:33,assets:new Blob(["asset"])})),
    write:vi.fn(async (row:LocalAutosaveRecord)=>({projectId:row.projectId!,snapshotId:"asset-snapshot",bytes:100,savedAt:row.savedAt,name:row.name!,source:"app-cache" as const})),
    inventory:async()=>({items:[],issues:[]})};
  const storage=createDesktopRecoveryStorage(invoke as unknown as Parameters<typeof createDesktopRecoveryStorage>[0],cache);
  return {storage,invoke,rows,cache};
}
const rec=(projectId:string,text="actual JSON")=>({text,savedAt:Date.now(),projectId,name});
describe("desktop recovery bridge routing",()=>{
  it("writes and reads the actual existing desktop recovery commands with opaque document identity",async()=>{
    const f=fixture(),signal=new AbortController().signal;
    const a=await f.storage.write(rec("doc-A"),signal,()=>true) as RecoveryHeader;
    const b=await f.storage.write(rec("doc-B"),signal,()=>true) as RecoveryHeader;
    expect(a.source).toBe("native");expect(b.projectId).toBe("doc-B");
    expect(f.invoke).toHaveBeenCalledWith("project_autosave_snapshot",{projectId:"doc-A",documentJson:"actual JSON"});
    expect((await f.storage.inventory!()).issues).toEqual(["Previous snapshot is damaged."]);
    expect(await f.storage.read(a)).toMatchObject({text:"actual JSON",projectId:"doc-A"});
    f.rows.delete(a.snapshotId);await expect(f.storage.read(a)).rejects.toThrow(/damaged/i);
    expect(await f.storage.read(b)).toMatchObject({projectId:"doc-B"});
  });
  it("keeps asset-bearing recovery complete in one explicitly labelled app-cache record, never false native geometry-only success",async()=>{
    const f=fixture(),row={...rec("doc-C"),assets:new Blob(["complete asset package"])};
    expect(await f.storage.write(row,new AbortController().signal,()=>true)).toMatchObject({source:"app-cache"});
    expect(f.invoke).not.toHaveBeenCalled();expect(f.cache.write).toHaveBeenCalledOnce();
  });
  it("serializes native writes, skipping a queued stale record before it reaches storage",async()=>{
    const f=fixture();const invoke=f.invoke.getMockImplementation()!;let release!:()=>void;let current=true;
    f.invoke.mockImplementationOnce(async(...args)=>{await new Promise<void>(resolve=>release=resolve);return invoke(...args);});
    const first=f.storage.write(rec("same","old"),new AbortController().signal,()=>true);
    await vi.waitFor(()=>expect(release).toBeTypeOf("function"));
    const stale=f.storage.write(rec("same","stale"),new AbortController().signal,()=>current);
    const newest=f.storage.write(rec("same","newest"),new AbortController().signal,()=>true);
    current=false;release();await first;expect(await stale).toBe(false);await newest;
    expect(f.invoke.mock.calls.filter(([c])=>c==="project_autosave_snapshot").map(([,args])=>args?.documentJson)).toEqual(["old","newest"]);
  });
  it("propagates real bridge failure reasons, instead of labelling an unconfirmed write saved",async()=>{
    const f=fixture();f.invoke.mockRejectedValueOnce({code:"interrupted_snapshot",message:"Previous autosave interrupted"});
    await expect(f.storage.write(rec("doc"),new AbortController().signal,()=>true)).rejects.toMatchObject({message:"Previous autosave interrupted"});
  });
});

it("preserves a Chromium quota DOMException name even if its message is blank",()=>{
  expect(recoveryError(new DOMException("","QuotaExceededError"))).toBe("QuotaExceededError");
  expect(recoveryError({code:"interrupted_snapshot",message:""})).toBe("interrupted_snapshot");
});
