import {describe,expect,it,vi} from "vitest";
import {saveToPickedExportV2,type PickedExportFileV2} from "./saveExactExchangeV2";

const bytes=new Uint8Array([0,1,255,4,8]);
function destination(){
  let staged:Blob|undefined,stored=new Blob(["previous"]);
  const writer={write:vi.fn(async(data:Blob)=>{staged=data;}),close:vi.fn(async()=>{if(staged)stored=staged;}),
    abort:vi.fn(async()=>{staged=undefined;})};
  const file:PickedExportFileV2={name:"chosen.3dm",createWritable:vi.fn(async()=>writer),getFile:vi.fn(async()=>stored)};
  return {file,writer,read:()=>stored.text()};
}
const deliver=(choose:()=>Promise<PickedExportFileV2|undefined>,current=()=>true)=>
  saveToPickedExportV2(choose,"project.3dm","application/octet-stream",bytes,current);
describe("user-selected exact file delivery",()=>{
  it("writes the selected handle, closes and verifies the actual bytes before confirming",async()=>{
    const {file,writer}=destination();
    expect(await deliver(async()=>file)).toEqual({ok:true,delivery:"savedVerified",filename:"chosen.3dm"});
    expect(writer.write).toHaveBeenCalledOnce();expect(writer.close).toHaveBeenCalledOnce();expect(file.getFile).toHaveBeenCalledOnce();
    expect(new Uint8Array(await (await file.getFile()).arrayBuffer())).toEqual(bytes);
  });
  it("returns cancellation, not a download, when either chooser is dismissed",async()=>{
    expect(await deliver(async()=>undefined)).toMatchObject({ok:false,code:"saveCancelled"});
    expect(await deliver(async()=>{throw new DOMException("Cancel","AbortError");})).toMatchObject({ok:false,code:"saveCancelled"});
  });
  it("does not open a writer when the document changed in the chooser or the user's extension is invalid",async()=>{
    const {file}=destination();
    expect(await deliver(async()=>file,()=>false)).toMatchObject({ok:false,code:"staleRevision"});
    expect(await deliver(async()=>({...file,name:"wrong.svg"}))).toMatchObject({ok:false,code:"invalidExtension"});
    expect(file.createWritable).not.toHaveBeenCalled();
  });
  it("aborts uncommitted bytes on revision drift while writing and preserves the prior file",async()=>{
    const {file,writer,read}=destination();let current=true;
    const write=writer.write.getMockImplementation()!;
    writer.write.mockImplementation(async(blob)=>{await write(blob);current=false;});
    expect(await deliver(async()=>file,()=>current)).toMatchObject({ok:false,code:"staleRevision"});
    expect(writer.abort).toHaveBeenCalledOnce();expect(writer.close).not.toHaveBeenCalled();
    expect(await read()).toBe("previous");
  });
  it("distinguishes an unverified post-close file from a confirmed save",async()=>{
    const {file,writer}=destination();
    file.getFile=async()=>new Blob([new Uint8Array([0,1,254,4,8])]);
    expect(await deliver(async()=>file)).toMatchObject({ok:false,code:"saveUnverified"});expect(writer.close).toHaveBeenCalledOnce();
  });
});
