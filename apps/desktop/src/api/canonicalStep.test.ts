import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { isCanonicalKernelEnabled, runCanonical, type CanonicalBody, type PlanarStepRequest } from "./canonicalKernel";

const io = vi.hoisted(() => ({ worker:vi.fn(), native:vi.fn(), isNative:vi.fn() }));
vi.mock("./kernelWorker",()=>({ kernelWorker:()=>io.worker }));
vi.mock("./bridge",()=>({ isTauriRuntime:io.isNative }));
vi.mock("@tauri-apps/api/core",()=>({ invoke:io.native }));

// Transport fixture, not a CAD reader. Rust certifies the graph and writes AP214.
const body = {
  format:"tomo.brep/1", shell:{id:"shell-a"}, faces:[{id:"f1"}],
} as CanonicalBody;
const request: PlanarStepRequest = {protocolVersion:1,unit:"m",op:"exportPlanarStep",body};
const step = `ISO-10303-21;
HEADER;
FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));
ENDSEC;
DATA;
#1=ADVANCED_FACE('',(#2),#3,.T.);
#4=CLOSED_SHELL('',(#1));
#5=MANIFOLD_SOLID_BREP('',#4);
#6=(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.));
#7=ADVANCED_BREP_SHAPE_REPRESENTATION('',(#8,#5),#9);
ENDSEC;
END-ISO-10303-21;
`;
const reply = {protocolVersion:1,unit:"m",ok:true,shellId:"shell-a",step};
beforeEach(()=>{vi.resetAllMocks();vi.stubGlobal("__CANONICAL_KERNEL__",true)});
afterEach(()=>vi.unstubAllGlobals());

it("has no fallback when disabled or the binary lacks this operation",async()=>{
  vi.stubGlobal("__CANONICAL_KERNEL__",false);
  expect(isCanonicalKernelEnabled()).toBe(false);
  expect(await runCanonical(request)).toMatchObject({ok:false,error:"kernelUnavailable"});
  expect(io.worker).not.toHaveBeenCalled();
  vi.stubGlobal("__CANONICAL_KERNEL__",true);
  io.worker.mockResolvedValue(JSON.stringify({...reply,ok:false,error:"invalidRequest"}));
  expect(await runCanonical(request)).toMatchObject({ok:false,error:"invalidRequest"});
  expect(io.native).not.toHaveBeenCalled();
});

it("sends one graph on either transport and never mutates it",async()=>{
  const input=JSON.stringify(request);
  io.worker.mockResolvedValue(JSON.stringify(reply));
  expect(await runCanonical(request)).toEqual(reply);
  expect(io.worker).toHaveBeenCalledWith(input);
  io.isNative.mockReturnValue(true);
  io.native.mockResolvedValue(JSON.stringify(reply));
  expect(await runCanonical(request)).toEqual(reply);
  expect(io.native).toHaveBeenCalledWith("body_command",{input});
  expect(JSON.stringify(request)).toBe(input);
});

it("rejects a mismatched shell, mesh fallback and damaged or oversized STEP",async()=>{
  for(const patch of [
    {shellId:"shell-b"},{unit:"mm"},{protocolVersion:2},{localMesh:{}},{step:42},
    ...["", "POLYLINE", step.slice(0,-4), step.replace("HEADER;","HEADER;\0"),
      step.replace("HEADER;","HEADER;非"), step.replace("HEADER;","HEADER;"+" ".repeat(1024*1024)),
      step.replace(".MILLI.","$"), step.replace("ADVANCED_FACE","FACE"), step+step,
      step.replace("#4);","#3);"),step.replace("#4);","#4);\n#10=MANIFOLD_SOLID_BREP('',#4);"),
    ].map(step=>({step})),
  ]){
    io.worker.mockResolvedValueOnce(JSON.stringify({...reply,...patch}));
    expect(await runCanonical(request)).toMatchObject({ok:false,error:"invalidKernelReply"});
  }
});

it("does not dispatch multiple bodies or another authority",async()=>{
  for(const invalid of [{...request,body:[body]}, {...request,bodies:[body]}, {...request,body:{...body,shell:{id:""}}}])
    expect(await runCanonical(invalid as PlanarStepRequest)).toMatchObject({ok:false,error:"invalidRequest"});
  expect(io.worker).not.toHaveBeenCalled();
});

it("cancels before dispatch or while awaiting a late reply without stopping other requests",async()=>{
  const c=new AbortController();
  c.abort();
  expect(await runCanonical(request,c.signal)).toMatchObject({ok:false,error:"cancelled"});
  expect(io.worker).not.toHaveBeenCalled();
  let release!: (v:string)=>void;
  io.worker.mockReturnValueOnce(new Promise<string>(resolve=>{release=resolve}));
  const next=new AbortController();
  const late=runCanonical(request,next.signal);
  next.abort();
  expect(await late).toMatchObject({ok:false,error:"cancelled"});
  io.worker.mockResolvedValueOnce(JSON.stringify(reply));
  expect(await runCanonical(request)).toEqual(reply);
  release(JSON.stringify(reply));
  expect(await late).toMatchObject({ok:false,error:"cancelled"});
});
