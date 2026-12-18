import {expect,it,vi} from "vitest";
import type {KernelSessionCheckpoint} from "../api/kernelSession";
import type {KernelSessionProjectArchive} from "../core/kernelSessionProject";
import {serializeTomo3DProjectStrict} from "../core/projectIO";
import checkpointJson from "../core/kernelSessionProjectWitness.json";
import {restoreSameKernelProject,type WarmKernelLease,type WarmRestoreReply} from "./warmKernelProject";

function fixture() {
  const archive:KernelSessionProjectArchive={
    app:"TOMO3D",schemaVersion:"tomo3d.project.kernel-session/1",
    kernelCheckpoint:structuredClone(checkpointJson) as unknown as KernelSessionCheckpoint,
    projectMetadata:JSON.parse(serializeTomo3DProjectStrict({name:"Warm staged",savedAt:"2026-12-18T00:00:00.000Z"})),
  };
  const {documentId,revision:checkpointRevision}=archive.kernelCheckpoint;
  const revision=9,nextRevision=10;
  const validated:WarmRestoreReply={ok:true,protocolVersion:1,documentId,revision,bodies:[],
    restoreValidation:{checkpointRevision,nextRevision}};
  const final:WarmRestoreReply={ok:true,protocolVersion:1,documentId,revision:nextRevision,bodies:[]};
  const current=vi.fn(()=>true),release=vi.fn(),quarantine=vi.fn(),publish=vi.fn(()=>true);
  const preflight=vi.fn(async(_revision:number,_checkpoint:KernelSessionCheckpoint):Promise<WarmRestoreReply>=>validated);
  const restore=vi.fn(async(_revision:number,_checkpoint:KernelSessionCheckpoint):Promise<WarmRestoreReply>=>final);
  const confirm=vi.fn(async():Promise<boolean>=>true);
  const lease:WarmKernelLease={documentId,revision,current,release,quarantine,publish,preflight,restore};
  return {archive,validated,final,confirm,lease,current,release,quarantine,publish,preflight,restore};
}
it("validates, confirms, restores one identical immutable checkpoint and publishes only the final acknowledgement",async()=>{
  const f=fixture();
  expect(await restoreSameKernelProject(f.archive,()=>f.lease,f.confirm)).toEqual({kind:"restored"});
  expect(f.preflight).toHaveBeenCalledOnce();expect(f.confirm).toHaveBeenCalledOnce();expect(f.restore).toHaveBeenCalledOnce();
  const sent=f.preflight.mock.calls[0]![1];
  expect(f.restore.mock.calls[0]![1]).toBe(sent);
  expect(sent).not.toBe(f.archive.kernelCheckpoint);
  expect(Object.isFrozen(sent)).toBe(true);
  expect(Object.isFrozen(sent.undo[0])).toBe(true);
  expect(f.publish).toHaveBeenCalledWith(f.final,expect.objectContaining({name:"Warm staged"}));
  expect(f.release).toHaveBeenCalledOnce();
});
it("cancel and preflight stale do not send restore, publish, or quarantine a known live authority",async()=>{
  const cancel=fixture();cancel.confirm.mockResolvedValue(false);
  expect(await restoreSameKernelProject(cancel.archive,()=>cancel.lease,cancel.confirm)).toEqual({kind:"cancelled"});
  expect(cancel.restore).not.toHaveBeenCalled();expect(cancel.publish).not.toHaveBeenCalled();
  const stale=fixture();stale.preflight.mockImplementation(async()=>{stale.current.mockReturnValue(false);return stale.validated;});
  expect(await restoreSameKernelProject(stale.archive,()=>stale.lease,stale.confirm)).toEqual({kind:"stale"});
  expect(stale.confirm).not.toHaveBeenCalled();expect(stale.restore).not.toHaveBeenCalled();
  expect(cancel.quarantine).not.toHaveBeenCalled();expect(stale.quarantine).not.toHaveBeenCalled();
});
it("a newer intent or changed host metadata while confirming prevents final dispatch",async()=>{
  const f=fixture();f.confirm.mockImplementation(async()=>{f.current.mockReturnValue(false);return true;});
  expect(await restoreSameKernelProject(f.archive,()=>f.lease,f.confirm)).toEqual({kind:"stale"});
  expect(f.restore).not.toHaveBeenCalled();expect(f.publish).not.toHaveBeenCalled();expect(f.release).toHaveBeenCalledOnce();
});
it("refuses foreign ID or preview mixed into the preflight without confirming",async()=>{
  const f=fixture();f.preflight.mockResolvedValue({...f.validated,preview:{}});
  expect((await restoreSameKernelProject(f.archive,()=>f.lease,f.confirm)).kind).toBe("refused");
  expect(f.restore).not.toHaveBeenCalled();expect(f.confirm).not.toHaveBeenCalled();
  const foreign=fixture();
  expect((await restoreSameKernelProject(foreign.archive,()=>({...foreign.lease,documentId:"foreign"}),foreign.confirm)).kind).toBe("refused");
  expect(foreign.preflight).not.toHaveBeenCalled();
});
it("after final dispatch an ambiguous or superseded ACK quarantines instead of applying old host metadata or retrying",async()=>{
  const lost=fixture();lost.restore.mockRejectedValue(Error("lost response"));
  expect((await restoreSameKernelProject(lost.archive,()=>lost.lease,lost.confirm)).kind).toBe("quarantined");
  expect(lost.restore).toHaveBeenCalledOnce();expect(lost.quarantine).toHaveBeenCalledOnce();expect(lost.publish).not.toHaveBeenCalled();
  const superseded=fixture();
  superseded.restore.mockImplementation(async()=>{superseded.current.mockReturnValue(false);return superseded.final;});
  expect((await restoreSameKernelProject(superseded.archive,()=>superseded.lease,superseded.confirm)).kind).toBe("quarantined");
  expect(superseded.publish).not.toHaveBeenCalled();expect(superseded.restore).toHaveBeenCalledOnce();
});
it("bounded typed refusal does not publish; stale revision final ACK closes write authority",async()=>{
  const unavailable=fixture();
  unavailable.restore.mockResolvedValue({ok:false,error:{code:"invalidCheckpoint",message:"declined"}});
  expect((await restoreSameKernelProject(unavailable.archive,()=>unavailable.lease,unavailable.confirm)).kind).toBe("refused");
  expect(unavailable.quarantine).not.toHaveBeenCalled();expect(unavailable.publish).not.toHaveBeenCalled();
  const stale=fixture();stale.restore.mockResolvedValue({ok:false,error:{code:"staleRevision",message:"outdated"}});
  expect((await restoreSameKernelProject(stale.archive,()=>stale.lease,stale.confirm)).kind).toBe("quarantined");
  expect(stale.publish).not.toHaveBeenCalled();
});
