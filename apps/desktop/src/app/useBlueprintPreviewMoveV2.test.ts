import {describe,expect,it,vi} from "vitest";
import {blueprintPreviewDrawReceipt} from "../core/blueprint/blueprintPreviewDraw";
import {buildCatalog} from "../core/blueprint/catalog";
import {findCommandSpec} from "../rhino/commands";
import type {BlueprintGraph,EvaluationResult,InteractivePreview,InteractiveSessionState,InteractiveViewportPointFrame,TriMeshData} from "../types/blueprint";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {DocumentStore} from "./documentStore";
import {createOpenGate} from "./projectOpen";
import {createProjectReplace} from "./projectPersistence";
import {blueprintMovePreviewNodesV2,createBlueprintPreviewMoveControllerV2,type BlueprintPreviewMovePortsV2} from "./useBlueprintPreviewMoveV2";

vi.mock("../api/bridge", () => ({createEvaluationBackend: () => {throw Error("Use the supplied worker fixture");}}));
const parsed={spec:findCommandSpec("Move")!,rawArgs:"",options:{},hasExplicitArgs:false};
const boxGraph=():BlueprintGraph=>({name:"move",version:"1",description:"",
  nodes:[{id:"box",kind:"solid.box",params:{},position:[0,0]}],wires:[]});
function result(node:string,id:string):EvaluationResult {
  return {meshes:[{id,name:id,layer:"Default",color:[1,2,3],positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[],indices:[0,1,2],edges:[]} as TriMeshData],
    curves:[],diagnostics:[],timings:[],total_duration_ms:1,freecad_sync_requested:false,
    exactBlueprint:{complete:true,pins:[{node,port:"geometry",status:"ready"}],visuals:[{entityId:id,node,port:"geometry"}]}};
}
function fixture(){
  let graph=boxGraph(), rendered=result("box","render-key");
  let pub: BlueprintPreviewMovePortsV2["graph"]["currentEvaluation"] = {graph,result:rendered,revision:2};
  let session:InteractiveSessionState|null=null, preview:InteractivePreview|null=null, selected="", serial=0, version=1, enabled=true, renderPane=false;
  let native:ReturnType<BlueprintPreviewMovePortsV2["exact"]["active"]>, lease:ReturnType<BlueprintPreviewMovePortsV2["exact"]["current"]>;
  let blank={}, warming:Promise<void>|undefined;
  const workspace={session:{},revision:8,getKernelReadProjectionV2:()=>undefined};
  const frame:InteractiveViewportPointFrame={plane:WORLD_TOP_CPLANE,preset:"top",anyPane:true};
  const publishNative = () => {
    lease = {...lease!, revision: lease!.revision + 1};
    return {kind:"published",revision:lease.revision};
  };
  const bake=vi.fn(async(_lease:unknown,_request:unknown,_signal?:AbortSignal)=>publishNative());
  const owner={controller:{canSave:()=>true,bakeBlueprint:bake}} as unknown as NonNullable<typeof native>;
  const ensure=vi.fn<BlueprintPreviewMovePortsV2["exact"]["ensure"]>(async (eligible,fresh)=>{
    await warming;
    expect(fresh?.epoch).toBe(blank);
    if(!eligible()||!fresh?.claim(owner))return;
    native=owner;lease={documentId:"new-native",revision:0};blank={};
    return eligible()?owner:undefined;
  });
  const commit=vi.fn((before:BlueprintGraph,after:BlueprintGraph)=>{
    expect(before).toBe(graph);graph=after;pub=null;return true;
  });
  const travel=vi.fn(()=>true), compile=vi.fn(), nativeSelected=vi.fn(), changed=vi.fn();
  const selectNode=vi.fn((n:string,_ownsMove:boolean)=>{selected=n;});
  const host:BlueprintPreviewMovePortsV2={
    graph:{get current(){return graph;},get currentEvaluation(){return pub;}},
    result:()=>rendered,workspace,
    exact:{active:()=>native,current:()=>lease,blankEpoch:()=>native?undefined:blank,ensure},
    blankEligible:()=>!native,grouped:()=>false,activeLayer:()=>({name:"Fabrication",version,
      shell:{name:"Fabrication",color:[1,2,3]}}),
    eligibleViewport:()=>enabled&&!renderPane,ownsPreviewSelection:n=>n===selected,
    session:()=>session,setSession:s=>{session=s;},generation:()=>4,frame:()=>frame,frameCurrent:f=>f===frame,
    units:()=>"mm",cursor:()=>[.6,0,0],catalog:()=>new Map(buildCatalog().map(n=>[n.kind,n])),
    history:()=>({commit,travel}),compile,selectNode,nativeSelected,
    id:k=>k+"-"+ ++serial,log:vi.fn(),
  };
  const evaluate=vi.fn(async (draft:BlueprintGraph,_focus?:{node:string;port:string})=>result(draft.nodes[draft.nodes.length-1]!.id,"candidate-render"));
  const controller=createBlueprintPreviewMoveControllerV2(()=>host,p=>{preview=p;},changed,()=>({evaluate,dispose:vi.fn()}));
  const click=(p:[number,number,number])=>{const live=session!;live.exactDocumentPoint!(p,{session:live,frame,generation:4});};
  const target=async()=>{
    controller.pick("render-key");
    expect(controller.route(parsed)).toBe(true);
    click([0,0,0]);controller.hover([.6,0,0]);
    await vi.waitFor(()=>expect(preview).not.toBeNull());
  };
  return {controller,target,click,get session(){return session;},get graph(){return graph;},get preview(){return preview;},
    draw:()=>blueprintPreviewDrawReceipt(preview!)!.rendered(),ensure,bake,evaluate,commit,travel,compile,nativeSelected,publishNative, host,
    layerChange:()=>{version++;},workspaceChange:()=>{workspace.session={};},advanceRevision:()=>{workspace.revision++;},selectOrdinary:()=>{selected="";},
    closeSplit:()=>{enabled=false;controller.refresh();},
    showRender:(visible:boolean)=>{renderPane=visible;controller.refresh();},
    delayNative(){let resolve!:()=>void;warming=new Promise(r=>{resolve=r;});return resolve;},
    partial(){
      const bad={node:"broken",port:"geometry",status:"failed"} as const;
      graph={...graph,nodes:[...graph.nodes,{id:"broken",kind:"solid.box",params:{},position:[1,0]}]};
      rendered={...rendered,exactBlueprint:{...rendered.exactBlueprint!,complete:false,pins:[...rendered.exactBlueprint!.pins,bad]}};
      pub={graph,result:rendered,revision:3};
      return rendered;
    },
    groupPick(){
      rendered={...rendered,exactBlueprint:{...rendered.exactBlueprint!,pins:[{node:"box",port:"geometry",status:"ready",memberCount:2}]}};
      pub={graph,result:rendered,revision:3};
    },
    republish(){rendered=result("box","render-key");pub={graph,result:rendered,revision:3};},
    publishNode(node:string,id:string){rendered=result(node,id);pub={graph,result:rendered,revision:6};},
    replaceGraph(){graph={...graph,name:"different"};pub={graph,result:rendered,revision:5};},
    addAdjacentBody(){
      graph={...graph,nodes:[...graph.nodes,{id:"second",kind:"solid.box",params:{},position:[0,50]}]};
      const other=result("second","second-key"), first=result("box","render-key");
      rendered={...first,meshes:[...first.meshes,...other.meshes],exactBlueprint:{complete:true,
        pins:[...first.exactBlueprint!.pins,...other.exactBlueprint!.pins],visuals:[...first.exactBlueprint!.visuals!,...other.exactBlueprint!.visuals!]}};
      pub={graph,result:rendered,revision:4};
    },
  };
}

describe("viewport Blueprint Move controller",()=>{
  it("claims only a live viewport scalar pick and commits one linked graph edit after its display",async()=>{
    const f=fixture();
    expect(f.controller.route(parsed)).toBe(false);
    await f.target();expect(f.controller.ownsViewportGesture()).toBe(true);
    f.click([.6,0,0]);expect(f.commit).not.toHaveBeenCalled();
    f.draw();
    await vi.waitFor(()=>expect(f.commit).toHaveBeenCalledTimes(1));
    expect(f.graph.nodes[1]!.params.offset).toEqual({kind:"Vec3",value:{x:.6,y:0,z:0}});
    expect(f.ensure).not.toHaveBeenCalled();expect(f.bake).not.toHaveBeenCalled();
    expect(f.compile).toHaveBeenCalledOnce();
    expect(f.controller.travel("undo",true)).toBe(true);expect(f.travel).toHaveBeenCalledWith("undo");
    expect(f.controller.travel("undo",false)).toBeUndefined();
    expect(f.travel).toHaveBeenCalledOnce();
    f.travel.mockReturnValueOnce(false);expect(f.controller.travel("undo",true)).toBe(false);
  });

  it("keeps the new exact Move output selected after linked recompilation",async()=>{
    const f=fixture();await f.target();f.draw();f.click([.6,0,0]);
    await vi.waitFor(()=>expect(f.commit).toHaveBeenCalledOnce());
    await vi.waitFor(()=>expect(f.session).toBeNull());
    f.publishNode("node-1","moved-native");f.controller.refresh();
    expect(f.controller.selected()?.source).toEqual({node:"node-1",port:"geometry"});
    expect(f.controller.route(parsed)).toBe(true);
    f.controller.cancel();
  });
  it("does not steal a later ordinary selection when linked evaluation arrives",async()=>{
    const f=fixture();await f.target();f.draw();f.click([.6,0,0]);
    await vi.waitFor(()=>expect(f.commit).toHaveBeenCalledOnce());
    await vi.waitFor(()=>expect(f.session).toBeNull());
    f.selectOrdinary();f.publishNode("node-1","moved-native");f.controller.refresh();
    expect(f.controller.selected()).toBeUndefined();expect(f.controller.route(parsed)).toBe(false);
  });
  it("retains one selected, painted pin and creates its named-layer independent copy only on confirm",async()=>{
    const f=fixture(), before=f.graph;
    f.controller.pick("render-key");f.controller.setMode("independent");
    await f.target();f.draw();
    expect(f.ensure).not.toHaveBeenCalled();expect(f.bake).not.toHaveBeenCalled();
    f.session!.exactDocumentText!("600");
    await vi.waitFor(()=>expect(f.bake).toHaveBeenCalledTimes(1));
    expect(f.ensure).toHaveBeenCalledTimes(1);
    expect(f.bake.mock.calls[0]![0]).toEqual({documentId:"new-native",revision:0});
    expect(f.bake.mock.calls[0]![1]).toMatchObject({outputs:[{node:"node-1",port:"geometry",body:"body-3"}],
      layer:{create:{name:"Fabrication"},objects:[expect.any(String)]}});
    expect(f.graph).toBe(before);expect(f.commit).not.toHaveBeenCalled();
    await vi.waitFor(()=>expect(f.nativeSelected).toHaveBeenCalledWith("body-3",{documentId:"new-native",revision:1}));
    expect(f.controller.travel("undo",true)).toBeUndefined();
  });

  it("maps only healthy unique single bodies of a partial publication",async()=>{
    const f=fixture(), partial=f.partial();
    expect([...blueprintMovePreviewNodesV2(partial,partial)]).toEqual([["render-key","box"]]);
    expect(blueprintMovePreviewNodesV2(partial,{...partial}).size).toBe(0);
    const duplicate={...partial,meshes:[...partial.meshes,...partial.meshes]};
    expect(blueprintMovePreviewNodesV2(duplicate,duplicate).size).toBe(0);
    await f.target();
    expect(f.evaluate.mock.calls[0]![0].nodes.some(n=>n.id==="broken")).toBe(true);
    expect(f.evaluate).toHaveBeenCalledWith(expect.anything(),{node:"node-1",port:"geometry"});
    f.draw();f.click([.6,0,0]);
    await vi.waitFor(()=>expect(f.commit).toHaveBeenCalledOnce());
    expect(f.bake).not.toHaveBeenCalled();
  });

  it("does not write when the isolated selected output itself fails",async()=>{
    const f=fixture();f.partial();
    f.evaluate.mockImplementation(async draft=>{
      const focused=result(draft.nodes[draft.nodes.length - 1]!.id,"candidate-render");
      return {...focused,exactBlueprint:{...focused.exactBlueprint!,complete:false}};
    });
    f.controller.pick("render-key");f.controller.setMode("independent");
    expect(f.controller.route(parsed)).toBe(true);
    f.click([0,0,0]);f.click([.6,0,0]);
    await vi.waitFor(()=>expect(f.host.log).toHaveBeenCalledWith("info","Move: pick another destination or Esc."));
    expect(f.preview).toBeNull();
    expect(f.commit).not.toHaveBeenCalled();expect(f.ensure).not.toHaveBeenCalled();expect(f.bake).not.toHaveBeenCalled();
    f.session!.exactDocumentCancel!();
  });

  it("keeps the active Move and document unchanged if a recovery stage settles mid-gesture",async()=>{
    const f=fixture(), graph=f.graph, workspace=f.host.workspace.session;
    const beginOpen=createOpenGate(()=>({session:f.host.workspace.session,revision:f.host.workspace.revision,graph:f.graph}));
    const project={schemaVersion:2 as const,app:"TOMO3D" as const,savedAt:"",name:"Recovered",meshes:[],curves:[],
      layers:[{name:"Default",color:[255,255,255] as [number,number,number]}],activeLayer:"Default",blueprint:boxGraph()};
    const lease={documentId:"recovery",revision:0};
    const candidate={...lease,token:{},projectMetadata:project,current:()=>true,retire:async()=>{},
      projection:{...lease,caches:[],curveCaches:[],unavailable:[],undoDepth:0,redoDepth:0}};
    const publish=vi.fn(()=>true),installAssets=vi.fn(),reset=vi.fn();
    let settle!:()=>void;
    const ready=new Promise<void>(r=>{settle=r;});
    const adoptV2=vi.fn<Parameters<typeof createProjectReplace>[0]["adoptV2"]>(async(_raw,current,install)=>{
      expect(current()).toBe(true);
      await ready;
      expect(current()).toBe(false);
      return install(candidate);
    });
    const replace=createProjectReplace({store:new DocumentStore(),legacyKernel:()=>null,interactive:()=>!!f.session,
      currentProjectName:()=>"Move",readCurrentSaveProject:()=>({}),rustProjectLocked:()=>false,refuseRustReplacement:()=>false,
      hasProjectWork:()=>false,blankLayoutSheet:undefined,confirm:()=>true,lang:"en",log:f.host.log,setStatus:vi.fn(),
      publish,adoptV2,setPendingCold:vi.fn(),resetBeforeLegacyPublish:reset,
      afterPublish:async()=>({ready:true,visibilityOnOpen:null})});
    const recovery=replace(beginOpen(),{kind:"legacy",project},"Local recovery.tomo3d.json",false,"recovery-stage",undefined,installAssets);
    await vi.waitFor(()=>expect(adoptV2).toHaveBeenCalledOnce());
    await f.target();
    const active=f.session,preview=f.preview;
    settle();
    expect(await recovery).toBe(false);
    expect(f.session).toBe(active);expect(f.preview).toBe(preview);
    expect(f.graph).toBe(graph);expect(f.host.workspace.session).toBe(workspace);
    expect(publish).not.toHaveBeenCalled();expect(reset).not.toHaveBeenCalled();expect(installAssets).not.toHaveBeenCalled();
    expect(f.bake).not.toHaveBeenCalled();expect(f.commit).not.toHaveBeenCalled();
    f.controller.cancel();
  });

  it("does not steal selection after replacement or focus loss during an authoritative Bake",async()=>{
    for(const change of [(f:ReturnType<typeof fixture>)=>{f.workspaceChange();f.controller.refresh();},
        (f:ReturnType<typeof fixture>)=>f.selectOrdinary()]){
      const f=fixture();let resolve!:(value:{kind:string;revision:number})=>void;
      const pending=new Promise<{kind:string;revision:number}>(r=>{resolve=r;});
      f.bake.mockImplementationOnce(()=>pending);
      f.controller.pick("render-key");f.controller.setMode("independent");
      await f.target();f.draw();f.click([.6,0,0]);
      await vi.waitFor(()=>expect(f.bake).toHaveBeenCalledOnce());
      change(f);resolve(f.publishNative());
      await vi.waitFor(()=>expect(f.session).toBeNull());
      expect(f.nativeSelected).not.toHaveBeenCalled();expect(f.commit).not.toHaveBeenCalled();
    }
  });

  it("inspects an ordinary grouped preview without claiming model move selection",()=>{
    const f=fixture();f.groupPick();f.controller.pick("render-key");
    expect(f.host.selectNode).toHaveBeenCalledWith("box",false);
    expect(f.controller.selected()).toBeUndefined();
    expect(f.controller.route(parsed)).toBe(false);
  });

  it("keeps choices local to the picked native address and document graph, frozen per gesture",async()=>{
    const f=fixture();f.addAdjacentBody();
    f.controller.pick("render-key");f.controller.setMode("independent");
    f.controller.pick("second-key");expect(f.controller.mode()).toBe("linked");
    f.controller.pick("render-key");expect(f.controller.mode()).toBe("independent");
    await f.target();f.controller.setMode("linked");f.draw();f.click([.6,0,0]);
    await vi.waitFor(()=>expect(f.bake).toHaveBeenCalledOnce());
    expect(f.commit).not.toHaveBeenCalled();
    f.controller.pick("render-key");f.controller.setMode("independent");
    f.replaceGraph();f.controller.pick("render-key");expect(f.controller.mode()).toBe("linked");
  });

  it("Escape or split close retires a pending viewport draw without any native open or graph write",async()=>{
    for (const cancel of [(f:ReturnType<typeof fixture>)=>f.session!.exactDocumentCancel!(),(f:ReturnType<typeof fixture>)=>f.closeSplit()]) {
      const f=fixture();f.controller.pick("render-key");f.controller.setMode("independent");await f.target();
      const ticket=blueprintPreviewDrawReceipt(f.preview!)!;
      f.click([.6,0,0]);cancel(f);
      expect(await ticket.done).toBe("retired");
      expect(f.bake).not.toHaveBeenCalled();expect(f.ensure).not.toHaveBeenCalled();expect(f.commit).not.toHaveBeenCalled();
    }
  });

  it("switching the same split to Render retires the Move and restores Blueprint editing on return",async()=>{
    const f=fixture(), graph=f.graph, revision=f.host.workspace.revision;
    await f.target();
    const active=f.session!, ticket=blueprintPreviewDrawReceipt(f.preview!)!;
    f.click([.6,0,0]);
    f.showRender(true);
    expect(await ticket.done).toBe("retired");
    expect(f.preview).toBeNull();
    expect(f.session).toBeNull();
    expect(f.controller.route(parsed)).toBe(false);
    active.exactDocumentFinish!();
    expect(f.graph).toBe(graph);
    expect(f.host.workspace.revision).toBe(revision);
    expect(f.commit).not.toHaveBeenCalled();
    expect(f.bake).not.toHaveBeenCalled();
    expect(f.ensure).not.toHaveBeenCalled();

    f.showRender(false);
    await f.target();f.draw();f.click([.6,0,0]);
    await vi.waitFor(()=>expect(f.commit).toHaveBeenCalledOnce());
    expect(f.bake).not.toHaveBeenCalled();
  });

  it("cannot claim the blank native owner if Escape expires the confirmed request during warmup",async()=>{
    const f=fixture(), warmed=f.delayNative();f.controller.pick("render-key");f.controller.setMode("independent");
    await f.target();f.draw();f.click([.6,0,0]);
    await vi.waitFor(()=>expect(f.ensure).toHaveBeenCalledOnce());
    f.session!.exactDocumentCancel!();warmed();await f.ensure.mock.results[0]!.value;
    expect(f.bake).not.toHaveBeenCalled();expect(f.commit).not.toHaveBeenCalled();
  });

  it("does not abort an already-dispatched native Bake on Escape or split close",async()=>{
    for(const cancel of [(f:ReturnType<typeof fixture>)=>f.session!.exactDocumentCancel!(),(f:ReturnType<typeof fixture>)=>f.closeSplit()]){
      const f=fixture();let resolve!:(value:{kind:string;revision:number})=>void;
      const pending=new Promise<{kind:string;revision:number}>(r=>{resolve=r;});f.bake.mockImplementationOnce(()=>pending);
      f.controller.pick("render-key");f.controller.setMode("independent");await f.target();f.draw();f.click([.6,0,0]);
      await vi.waitFor(()=>expect(f.bake).toHaveBeenCalledOnce());
      const signal=f.bake.mock.calls[0]![2];cancel(f);
      expect(signal?.aborted).not.toBe(true);
      resolve(f.publishNative());await pending;
      expect(f.bake).toHaveBeenCalledOnce();expect(f.commit).not.toHaveBeenCalled();expect(f.session).toBeNull();
      expect(f.nativeSelected).not.toHaveBeenCalled();
    }
  });
  it("hands Undo back to native after a sent independent write even if Escape kept graph focus",async()=>{
    const f=fixture();await f.target();f.draw();f.click([.6,0,0]);
    await vi.waitFor(()=>expect(f.session).toBeNull());
    f.publishNode("node-1","render-key");f.controller.refresh();
    expect(f.controller.travel("undo",true)).toBe(true);
    const complete=f.publishNative;
    let finish!:()=>void;
    const nativeReceipt=new Promise<ReturnType<typeof complete>>(resolve=>{finish=()=>resolve(complete());});
    f.bake.mockImplementationOnce(()=>nativeReceipt);
    f.controller.pick("render-key");f.controller.setMode("independent");
    await f.target();f.draw();f.click([.6,0,0]);
    await vi.waitFor(()=>expect(f.bake).toHaveBeenCalledOnce());
    f.session!.exactDocumentCancel!();
    finish();
    await vi.waitFor(()=>expect(f.controller.travel("undo",true)).toBeUndefined());
    expect(f.nativeSelected).not.toHaveBeenCalled();
    expect(f.commit).toHaveBeenCalledOnce();
  });

  it("keeps a dispatched Bake receipt through its own native revision publication",async()=>{
    const f=fixture();let resolve!:(value:{kind:string;revision:number})=>void;
    const pending=new Promise<{kind:string;revision:number}>(r=>{resolve=r;});f.bake.mockImplementationOnce(()=>pending);
    f.controller.pick("render-key");f.controller.setMode("independent");await f.target();f.draw();f.click([.6,0,0]);
    await vi.waitFor(()=>expect(f.bake).toHaveBeenCalledOnce());
    f.advanceRevision();f.controller.refresh();expect(f.session).not.toBeNull();
    resolve(f.publishNative());await pending;
    await vi.waitFor(()=>expect(f.nativeSelected).toHaveBeenCalledOnce());
    expect(f.bake).toHaveBeenCalledOnce();
  });
  it("rechecks the exact graph publication, layer version and shell workspace before claiming a write",async()=>{
    for (const stale of [(f:ReturnType<typeof fixture>)=>f.layerChange(),(f:ReturnType<typeof fixture>)=>f.republish(),(f:ReturnType<typeof fixture>)=>f.workspaceChange()]) {
      const f=fixture();await f.target();f.click([.6,0,0]);stale(f);f.controller.refresh();
      expect(f.commit).not.toHaveBeenCalled();expect(f.ensure).not.toHaveBeenCalled();expect(f.session).toBeNull();
    }
    const ordinary=fixture();ordinary.controller.pick("render-key");ordinary.selectOrdinary();
    expect(ordinary.controller.route(parsed)).toBe(false);
  });
});
