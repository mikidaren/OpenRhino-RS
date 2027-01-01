import {expect,it,vi} from "vitest";
import * as THREE from "three";
import {DocumentStore} from "../../documentStore";
import {createExactAppSessionV2} from "../../exactAppSessionV2";
import {createExactLineStartGateV2} from "../../exactLineAppToolV2";
import {createExactInteractionSelectionV2} from "../../exactInteractionSelectionV2";
import {bindKernelViewportV2} from "../../kernelViewportV2";
import {dispatchExactSelectionCommandV2} from "../../exactSelectionCommandsV2";
import {KernelReadDisplay} from "../../../viewport/kernelReadDisplay";
import {resolveCommandInput} from "../../../rhino/commands";
import {runParsedCommandV2,type RunParsedCommandV2Ports} from "./runParsedCommandV2";

it("routes an active ready empty exact owner rather than falling through to ordinary Selection",async()=>{
  const store=new DocumentStore("m"),requests:string[]=[];
  // Only transport is substituted. The controller, store/lease, renderer
  // residents and command dispatcher are the production implementations.
  const exactV2=createExactAppSessionV2(store,false,()=>({dispose:()=>{},async send(input){
    const {op,documentId}=JSON.parse(input);requests.push(op);
    return {kind:"reply",output:JSON.stringify({ok:true,protocolVersion:2,documentId,revision:0,
      result:op==="read"?{op,undoDepth:0,redoDepth:0,views:[]}:{op}})};
  }}),()=>"empty-exact");
  const picks=createExactInteractionSelectionV2(),display=new KernelReadDisplay(),scene=new THREE.Scene();
  scene.add(display.group);
  const legacy=vi.fn(async()=>{}),log=vi.fn();
  let visible=true;
  const ports={
    documentStore:store,exactV2,exactPicks:picks,log,executeParsedBody:legacy,
    primitiveGate:createExactLineStartGateV2(),featurePicker:{cancel:()=>{}},
    exactCurveEdit:{retireOrdered:()=>false,cancel:()=>{}},exactSurface:{cancel:()=>{}},solidTool:{cancel:()=>{}},
    exactEligible:()=>false,
    exactSelectionCommand:(name:string)=>dispatchExactSelectionCommandV2(name,{
      currentView:store.getKernelReadProjectionV2,currentLease:exactV2.current,picks,log,
      readCandidates:(filter,ids,purpose)=>{
        const view=store.getKernelReadProjectionV2();
        if(!view||!visible)return;
        display.sync(undefined,view);
        const binding={...bindKernelViewportV2(view,exactV2.current),picked:()=>{},curve:{readLease:exactV2.current,picked:()=>{}}};
        return {binding,result:display.selectLooseRootsV2(binding,filter,()=>true,()=>true,()=>true,ids,purpose)};
      },
    }),
  } as unknown as RunParsedCommandV2Ports;
  // Ordinary branch executes the standard parsed-body route. The exact
  // branch must not invoke that route even though locked() is false.
  const run=(name:string)=>runParsedCommandV2(ports,resolveCommandInput(name,undefined,{authority:exactV2.active()?"exactV2":"ordinary"})!);
  try{
    await run("SelAll");expect(legacy).toHaveBeenCalledOnce();legacy.mockClear();
    await exactV2.ensure(()=>true);
    expect(exactV2.current()?.revision).toBe(0);expect(exactV2.locked()).toBe(false);
    await run("SelAll");expect(log).toHaveBeenLastCalledWith("result","SelAll: 0 exact whole object(s) selected.");
    await run("Invert");expect(log).toHaveBeenLastCalledWith("result","Invert: 0 exact whole object(s) selected.");
    visible=false;
    await run("SelCrv");expect(log).toHaveBeenLastCalledWith("info",expect.stringContaining("Current exact viewport is unavailable"));
    expect(legacy).not.toHaveBeenCalled();expect(requests).toEqual(["open","read"]);
  }finally{display.dispose();}
});
