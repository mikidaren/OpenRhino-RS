import { describe, expect, it } from "vitest";
import { applyInteractivePoint, applyInteractiveTextInput, finishInteractiveSession, startInteractiveSession } from "./interactive";

function armed(current=()=>true) {
  return {...startInteractiveSession("Box",{Center:"No"},[]), exactToolbarBox:current};
}
function corners(s:ReturnType<typeof startInteractiveSession>=armed(), a:[number,number,number]=[1000,-2020,8], b:[number,number,number]=[1004,-2017,8]) {
  return applyInteractivePoint(applyInteractivePoint(s,a,"Default",[]).session!,b,"Default",[]).session!;
}
describe("exact Rhino primary toolbar Box reducer",()=>{
  it("hands the same positive and negative clicked / typed height to Rust without making a mesh",()=>{
    const placement=(z:number)=>({origin:{x:1002,y:-2018.5,z},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}});
    for(const height of [2.25,-2.25]) {
      const s=corners();
      const a=applyInteractivePoint(s,[1004,-2017,8+height],"Default",[]);
      const b=applyInteractiveTextInput(s,String(height),[999,222,123],"Default",[]);
      expect(a).toEqual(b);
      expect(a).toEqual({status:"commit",session:null,exactToolbarBox:{dims:[4,3,2.25],placement:placement(Math.min(8,8+height))}});
    }
  });
  it("fails closed on changed authority, noncoplanar base, center and degenerate height",()=>{
    const scenarios=[
      [corners(armed(()=>false)),10],
      [corners(armed(),[0,0,1],[1,1,2]),10],
      [corners({...armed(),options:{Center:"Yes"}}),10],
      [corners(),8],
    ] as const;
    for(const [s,z] of scenarios) {
      const r=applyInteractivePoint(s,[0,0,z],"Default",[]);
      expect(r.status).toBe("cancel");expect(r.newMeshes).toBeUndefined();expect(r.exactToolbarBox).toBeUndefined();
    }
    expect(finishInteractiveSession(armed(),"Default").status).toBe("cancel");
    expect(applyInteractiveTextInput(corners(),"750mm",[0,0,0],"Default",[]).newMeshes).toBeUndefined();
  });
  it("leaves the existing ordinary Box path untouched",()=>{
    const r=applyInteractiveTextInput(corners(startInteractiveSession("Box",{Center:"No"},[])),"2.25",[0,0,0],"Default",[]);
    expect(r.newMeshes).toHaveLength(1);expect(r.exactToolbarBox).toBeUndefined();
  });
});

it("cancels a Rust receipt after the picker retires and the command lease goes stale",async()=>{
  const input=applyInteractiveTextInput(corners(),"2.25",[0,0,0],"Default",[]).exactToolbarBox!;
  let live=true,confirm=0,cancel=0,publish=0;
  const {finishExactBox}=await import("../app/rhino/exactToolbarBox");
  await finishExactBox(input,()=>live,async()=>{
    live=false;
    return {mesh:{} as never,message:"test",cancel(){cancel++},confirm(){confirm++;return true}};
  },()=>{},()=>{publish++});
  expect([cancel,confirm,publish]).toEqual([1,0,0]);
});
it("reports Rust failure without publication",async()=>{
  const input=applyInteractiveTextInput(corners(),"2.25",[0,0,0],"Default",[]).exactToolbarBox!;
  let published=false; const messages:string[]=[];
  const {finishExactBox}=await import("../app/rhino/exactToolbarBox");
  await finishExactBox(input,()=>true,async()=>{throw Error("Rust rejection")},
    (_kind,message)=>messages.push(message),()=>{published=true});
  expect(messages).toEqual(["Rust rejection No geometry was created."]);expect(published).toBe(false);
});
