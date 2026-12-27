import {describe,expect,it,vi} from "vitest";
import {createKernelSessionV2Client} from "./kernelSessionV2";
import {matchesSurfacePreparationV2} from "./kernelPreparedSurfaceV2";
import captured from "./kernelOpenInterpWorkerReceipt.fixture.json";

// Chrome 151, verified 0cf4c962: captured native Uniform acknowledgement
// for two actual world-space endpoint directions. The unit ledger starts at zero.
const {request,reply}=captured;
const {mode,closed,...input}=request.feature;
const feature={...input,type:"open_interp_curve"} as const;
const command=reply.result.command;
const replace=(part:Record<string,unknown>)=>({...command,...part});
const replyAtZero=(c=command)=>JSON.stringify({...reply,revision:0,result:{...reply.result,command:c}});
type Fit=Parameters<typeof matchesSurfacePreparationV2>[0];
const target=feature as Fit;

async function replay(typed:boolean,c=command) {
  const worker={
    onmessage:null as ((event:{data:unknown})=>void)|null,
    postMessage:vi.fn(),terminate:vi.fn(),
  };
  const client=createKernelSessionV2Client({native:false,makeWorker:()=>worker as unknown as Worker});
  async function send(input:string,output:string) {
    const pending=client.send(input);
    const sent=worker.postMessage.mock.lastCall?.[0] as {id:number;input:string};
    expect(sent.input).toBe(input);
    worker.onmessage?.({data:{id:sent.id,output}});
    return pending;
  }
  const metadata={protocolVersion:2,documentId:request.documentId};
  const open=JSON.stringify({...metadata,op:"open"});
  const opened=JSON.stringify({...metadata,ok:true,revision:0,result:{op:"open"}});
  expect(await send(open,opened)).toEqual({kind:"reply",output:opened});
  return send(JSON.stringify({...request,expectedRevision:0,feature:typed?feature:request.feature}),replyAtZero(c));
}

describe("native open InterpCrv preparation receipt",()=>{
  it("preserves the old rejection and admits the captured result under its typed native operation",async()=>{
    expect(mode).toBe("interpolate");expect(closed).toBe(false);
    expect(await replay(false)).toMatchObject({kind:"transportError",code:"invalidReply"});
    expect(await replay(true)).toEqual({kind:"reply",output:replyAtZero()});
    expect(matchesSurfacePreparationV2(target,command)).toBe(true);
  });

  it.each([
    ["wrong output id",{...command,id:"elsewhere"}],
    ["closed output",{...command,closed:true}],
    ["bad clamping",{...command,knots:[-1,...command.knots.slice(1)]}],
    ["nonunit pole",{...command,controls:[[-4,-2,0,2],...command.controls.slice(1)]}],
  ] as const)("rejects %s at the original worker boundary",async(_name,bad)=>{
    expect(await replay(true,bad as typeof command)).toMatchObject({kind:"transportError",code:"invalidReply"});
  });

  it("binds the full request to count, degree, style, endpoints, all supplied points, and directions",()=>{
    const tweak=(i:number,j:number)=>command.controls.map((p,k)=>
      k===i?p.map((x,k)=>k===j?x+.1:x):p);
    expect(matchesSurfacePreparationV2({...target,knotStyle:"chord"},command)).toBe(false);
    expect(matchesSurfacePreparationV2({...target,startTangent:{type:"direction",vector:{x:0,y:-1,z:0}}},command)).toBe(false);
    expect(matchesSurfacePreparationV2({...target,endTangent:{type:"chord"}},command)).toBe(false);
    for(const controls of [tweak(0,0),tweak(1,0),tweak(3,1),tweak(5,1),tweak(6,1)]){
      expect(matchesSurfacePreparationV2(target,replace({controls}))).toBe(false);
    }
    expect(matchesSurfacePreparationV2(target,replace({degree:2,knots:[0,0,0,.2,.4,.6,.8,1,1,1]}))).toBe(false);
    expect(matchesSurfacePreparationV2({...target,startTangent:undefined,endTangent:undefined},command)).toBe(false);
    expect(matchesSurfacePreparationV2({...target,points:feature.points.slice(1)},command)).toBe(false);
  });

  it("keeps a style-only short curve linear and legacy point curves unchanged",()=>{
    const points=[{x:0,y:0,z:0},{x:2,y:0,z:0}],bodyId="short-style";
    const short={type:"nurbs_curve",id:bodyId,closed:false,degree:1,knots:[0,0,1,1],
      controls:[[0,0,0,1],[2,0,0,1]]};
    expect(matchesSurfacePreparationV2({type:"open_interp_curve",bodyId,points,knotStyle:"sqrt_chord"},short)).toBe(true);
    expect(matchesSurfacePreparationV2({type:"curve_points",bodyId,mode:"interpolate",closed:false,points},short)).toBe(true);
  });
});
