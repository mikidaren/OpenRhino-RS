import { describe, expect, it } from "vitest";
import { transferLocalAttachment } from "./nativeTomoAiAttachmentTransfer";

const MiB = 1024 * 1024;
function selectedFile(bytes:number) {
  const slices: [number,number][] = [];
  // Browser File.slice contract: the selected file is never read as one blob.
  const file = { name:"large.dwg", size:bytes, arrayBuffer:()=>{ throw Error("whole file read"); },
    slice(start:number,end:number) { slices.push([start,end]); return new Blob([new Uint8Array(Math.min(end,bytes)-start)]); }
  } as unknown as File;
  return {file,slices};
}
describe("local attachment transfer",()=>{
  it("streams a 33 MiB DWG without the old whole-file IPC refusal",async()=>{
    const {file,slices}=selectedFile(33*MiB+7);let transferred=0;
    const attachment=await transferLocalAttachment(file,"dwg",async req=>{
      if(req.action==="begin") {expect(req.bytes).toBe(file.size);return {id:"local-owner-transfer"};}
      if(req.action==="chunk") {expect(req.offset).toBe(transferred);const n=atob(req.base64).length;expect(n).toBeLessThanOrEqual(MiB);transferred+=n;return null;}
      if(req.action==="finish")return {id:"owned-drawing"};
      throw Error("unexpected cancellation");
    });
    expect(attachment.id).toBe("owned-drawing");expect(transferred).toBe(file.size);expect(slices.length).toBe(34);
  });
  it("cancels partial transfer on source read or IPC failure",async()=>{
    const {file}=selectedFile(MiB+1);const actions:string[]=[];
    await expect(transferLocalAttachment(file,"dwg",async req=>{
      actions.push(req.action);if(req.action==="begin")return {id:"partial"};
      if(req.action==="chunk")throw Error("write failed");return null;
    })).rejects.toThrow("write failed");expect(actions).toEqual(["begin","chunk","cancel"]);
  });
});