import {expect,it,vi} from "vitest";
import {runPrismCommand} from "../../api/prismKernel";
import type {ExactOwner} from "./prismArchive";
import {exactCommand} from "./prismPilot";

vi.mock("../../api/prismKernel",()=>({runPrismCommand:vi.fn(async()=>({ok:false,error:"kernelUnavailable"}))}));

const local={shellId:"b",solid:{}};
const owner:ExactOwner={shellId:"b",volume:1,triangleFaceIds:[],archive:{
  version:2,unit:"m",body:{local,placement:{origin:[1,2,3],xAxis:[1,0,0],yAxis:[0,1,0],zAxis:[0,0,1]}}
}};
const run=(args:string,who:ExactOwner|null=owner,current=true)=>
  exactCommand("ExactMove "+args,"Default","unused",who,null,()=>current);

it("requires a live placed solid and one finite, nonzero world delta before dispatch",async()=>{
  for(const args of ["","1","1 2","0 0 -0","1 1 1 1","1e10 0 0","0 NaN 0","1mm 0 0"])
    await expect(run(args)).rejects.toThrow(/ExactMove/);
  for(const who of [null,...([1,3,4] as const).map(version=>({...owner,archive:{version,unit:"m" as const,body:local}}))])
    await expect(run("1 2 3",who)).rejects.toThrow(/ExactMove/);
  await expect(run("1 2 3",owner,false)).rejects.toThrow();
  expect(runPrismCommand).not.toHaveBeenCalled();
  await expect(run("+.25 -.125 1.5")).rejects.toThrow(/kernelUnavailable/);
  expect(runPrismCommand).toHaveBeenCalledWith({...owner.archive,op:"translate",delta:[.25,-.125,1.5]});
});
