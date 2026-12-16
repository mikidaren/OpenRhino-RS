import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { runCanonical, type CanonicalBody, type CanonicalReply, type CanonicalRequest } from "./canonicalKernel";
import {resizeReceipt} from "./canonicalResize";
import fixture from "./canonicalBoxSideWitness.json";

const io=vi.hoisted(()=>({worker:vi.fn(),native:vi.fn(),isNative:vi.fn()}));
vi.mock("./kernelWorker",()=>({kernelWorker:()=>io.worker}));
vi.mock("./bridge",()=>({isTauriRuntime:io.isNative}));
vi.mock("@tauri-apps/api/core",()=>({invoke:io.native}));
beforeEach(()=>{vi.resetAllMocks();vi.stubGlobal("__CANONICAL_KERNEL__",true);});
afterEach(()=>vi.unstubAllGlobals());

type Sample={faceId:string;distance:number;reply:Extract<CanonicalReply,{ok:true}>};
const before=fixture.before as unknown as CanonicalBody;
const samples=fixture.samples as unknown as Sample[];
const req=({faceId,distance}:Sample):CanonicalRequest=>({op:"resizeFace",protocolVersion:1,unit:"m",body:before,faceId,distance});

it.each(samples)("accepts Rust-validated $faceId through both bridge paths",async s=>{
  for(const native of [false,true]) {
    io.isNative.mockReturnValue(native);
    (native?io.native:io.worker).mockResolvedValueOnce(JSON.stringify(s.reply));
    expect(await runCanonical(req(s))).toEqual(s.reply);
  }
});

it("correlates the physical oriented ring despite opaque ID and table order",()=>{
  const s=samples[0]!,after=structuredClone(s.reply.body);
  for(const table of [after.vertices,after.edges,after.loops,after.coedges,after.faces])table.reverse();
  expect(resizeReceipt(before,s.faceId,s.distance)?.matches(after)).toBe(true);
});

it.each(["opposite","orthogonal","wrong-sign","shifted-frame","edge-id","wrong-face"] as const)(
  "rejects %s instead of treating any rectangular reply as the requested edit",kind=>{
    const s=samples[0]!,after=structuredClone(s.reply.body);
    let face=s.faceId;
    if(kind==="opposite")after.vertices.find(v=>v.point[0]===-4)!.point[0]-=.25;
    if(kind==="orthogonal")after.vertices[0]!.point[1]+=.25;
    if(kind==="wrong-sign")after.vertices.filter(v=>v.point[0]===4.25).forEach(v=>{v.point[0]=3.75;});
    if(kind==="shifted-frame")after.placement.origin.y+=.25;
    if(kind==="edge-id")after.edges[0]!.id="wrong-stable-edge";
    if(kind==="wrong-face")face=samples[2]!.faceId;
    expect(resizeReceipt(before,face,s.distance)?.matches(after)).toBe(false);
});

it("refuses unsupported, incoherent, and collapsed side requests",()=>{
  const s=samples[0]!,nonBox=fixture.nonBox as unknown as CanonicalBody;
  const wall=nonBox.faces.find(f=>f.id.includes("/wall/"))!.id;
  expect(resizeReceipt(nonBox,wall,.25)).toBeUndefined();
  expect(resizeReceipt(before,s.faceId,-8)).toBeUndefined();
  expect(resizeReceipt(before,s.faceId,0)).toBeUndefined();
  const incoherent=structuredClone(before);
  const loop=incoherent.loops.find(l=>l.id===incoherent.faces.find(f=>f.id===s.faceId)!.loops[0])!;
  const use=incoherent.coedges.find(c=>c.id===loop.first)!;
  use.reversed=!use.reversed;
  expect(resizeReceipt(incoherent,s.faceId,.25)).toBeUndefined();
});
