import {it,expect} from "vitest";
import {issueDrawing,readDrawing} from "./make2dDrawingRequestB1";
import {parseDrawingCommand} from "./make2dWorkbenchB1";
const opts=parseDrawingCommand("Make2D","Iso 1:50","ft")!;
const data={op:"export_exact",format:"make2d",views:[{name:"isometric",strokes:[
  {source:"wall",layer:"hidden",points:[[1,2],[3,4]]},{source:"wall",layer:"section",points:[[4,4],[1,1]]}]}],
  summary:{bodies:1,curves:0,skipped:2}};
it("reads the Rust drawing without recomputing segments or losing layer classes",async()=>{
  const reqs:string[]=[];const lease={documentId:"building",revision:4};
  const owner={documentId:"building",controller:{canSave:()=>true},client:{send:async(s:string)=>{
    reqs.push(s);return {kind:"reply" as const,output:JSON.stringify({ok:true,protocolVersion:2,...lease,result:data})};}}};
  const reply=await issueDrawing({active:()=>owner,current:()=>lease},opts,{scope:{ids:["wall","curve"]}});
  expect(readDrawing(reply)).toEqual(data);
  expect(JSON.parse(reqs[0]!)).toMatchObject({expectedRevision:4,documentId:"building",op:"export_exact",
    export:{format:"make2d",output:"drawing",scope:{ids:["wall","curve"]},view:"isometric",scaleDenominator:50,unit:"ft"}});
});
it("does not publish a reply after switching projects",async()=>{
  let switched=false;const lease={documentId:"building",revision:4};const owner={documentId:"building",controller:{canSave:()=>true},client:{send:async()=>{
    switched=true;return {kind:"reply" as const,output:JSON.stringify({ok:true,protocolVersion:2,...lease,result:data})};}}};
  await expect(issueDrawing({active:()=>owner,current:()=>({...lease,documentId:switched?"other":"building"})},opts,{})).rejects.toThrow(/changed/i);
});
