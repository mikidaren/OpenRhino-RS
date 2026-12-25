import {prepareExactAiActionV2,type AiExactBoxMetresV2} from "../ai/exactAiActionV2";
import {makeBox} from "../core/geometry/meshBuilders";
import {prepareSelectedMove,selectedMoveLabel} from "../app/selectedMoveReceipt";
import type {MeshTargetScope} from "../app/rhino/meshTargets";
import type {BlockScene} from "../app/blockTransaction";
import {parseDxfText,cadDocumentToScene} from "../cad/tomoCad";
import {allocateCadIds} from "../cad/allocateCadIds";
import {captureCadDrawingBatch,prepareDrawingExtrusion} from "../app/aiDrawingEvidence";
import {DocumentStore} from "../app/documentStore";
import type {TriMeshData} from "../types/blueprint";
import {beforeEach, expect, it, vi} from "vitest";
import {generateTomoAiPlan, planTomoAiLocal, TOMO_AI_CONFIG_STORAGE_KEY} from "../ai/tomoAiEngine";
import {TomoAIPanel} from "./TomoAIPanel";
import {desktopReview} from "../ai/desktopPlan";
vi.mock("../ai/desktopPlan",()=>({desktopReview:vi.fn(),hasDesktopPlan:true}));

const hooks=vi.hoisted(()=>{
  let index=0;
  let slots:unknown[]=[];
  let effects:(()=>unknown)[]=[];
  function position<T>(init:()=>T):[number,T] {
    const i=index++;
    if (!(i in slots)) slots[i]=init();
    return [i,slots[i] as T];
  }
  return {
    restart(){index=0;slots=[];effects=[];},
    render(){index=0;effects=[];},
    useEffect(effect:()=>unknown){effects.push(effect);},
    flushEffects(){for(const effect of effects)effect();},
    useRef<T>(value:T){return position(()=>({current:value}))[1];},
    useState<T>(init:T|(()=>T)){
      const [i,value]=position(()=>typeof init==="function" ? (init as ()=>T)() : init);
      const set=(next:T|((previous:T)=>T))=>{
        slots[i]=typeof next==="function" ? (next as (previous:T)=>T)(slots[i] as T) : next;
      };
      return [value,set];
    },
  };
});
vi.mock("react",async original=>({
  ...await original<typeof import("react")>(),
  useRef:hooks.useRef,useState:hooks.useState,
  useMemo:(compute:()=>unknown)=>compute(),useEffect:hooks.useEffect,
}));

vi.mock("../ai/tomoAiEngine", async original=>{
  const actual=await original<typeof import("../ai/tomoAiEngine")>();
  return {...actual,generateTomoAiPlan:vi.fn(actual.generateTomoAiPlan),planTomoAiLocal:vi.fn(actual.planTomoAiLocal)};
});

type Node={type?:unknown;props?:Record<string,unknown>};
function all(node:unknown):Node[]{
  if(Array.isArray(node))return node.flatMap(all);
  if(!node||typeof node!=="object")return [];
  const child=node as Node;
  return [child,...all(child.props?.children)];
}
function findByLabel(tree:unknown,label:string):Node {
  return all(tree).find(n=>n.props?.["aria-label"]===label)!;
}
function findButton(tree:unknown,label:string):Node {
  function text(node:unknown):string{
    if(typeof node==="string")return node;
    return Array.isArray(node)?node.map(text).join(""):"";
  }
  return all(tree).find(n=>n.type==="button"&&text(n.props?.children).trim()===label)!;
}
function click(node:Node){return (node.props!.onClick as ()=>void|Promise<void>)();}
function type(node:Node,value:string){(node.props!.onChange as (e:{target:{value:string}})=>void)({target:{value}});}

beforeEach(()=>{hooks.restart();vi.clearAllMocks();});

it.each(["success","failed","edited","closed","switched"])("keeps local review read-only when %s",async mode=>{
  let resolve!:(value:string)=>void, reject!:()=>void;
  vi.mocked(desktopReview).mockReturnValueOnce(new Promise<string>((ok,no)=>{resolve=ok;reject=no;}));
  const onRunCommand=vi.fn(),prepareExactBoxV2=vi.fn();
  let open=true, current=true;
  function render(){hooks.render();return TomoAIPanel({open,onClose:()=>{},onRunCommand,
    prepareExactBoxV2,exactProjectLocked:()=>true,isCurrentProject:()=>current});}
  const text="Draw a box 3 × 4 × 5 m";
  type(findByLabel(render(),"Natural-language plan prompt"),text);
  const task=click(findButton(render(),"TOMOAI read-only plan"));
  expect(desktopReview).toHaveBeenCalledWith(text,expect.stringMatching(/^panel-\d+$/),false);
  if(mode==="edited")type(findByLabel(render(),"Natural-language plan prompt"),"different");
  if(mode==="closed"){open=false;render();hooks.flushEffects();open=true;}
  if(mode==="switched")current=false;
  if(mode==="failed")reject();else resolve("Box 3 × 4 × 5 m");
  await task;
  const view=render();
  expect(panelText(view).includes("Box 3 × 4 × 5 m")).toBe(mode==="success");
  if(mode==="switched")expect(findButton(view,"TOMOAI read-only plan").props?.disabled).toBe(false);
  expect(findButton(view,"Run").props?.disabled).toBe(true);
  click(findButton(view,"Run"));
  for(const fn of [prepareExactBoxV2,onRunCommand,generateTomoAiPlan,planTomoAiLocal])expect(fn).not.toHaveBeenCalled();
});
it("does not let an old V2 Run callback consume a newer preview",async()=>{
  const onRunCommand=vi.fn();
  const confirmOld=vi.fn(async()=>"published" as const),confirmNew=vi.fn(async()=>"published" as const);
  const cancelOld=vi.fn();
  const prepareExactBoxV2=vi.fn().mockReturnValueOnce({cancel:cancelOld,confirm:confirmOld})
    .mockReturnValueOnce({cancel:vi.fn(),confirm:confirmNew});
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareExactBoxV2});}
  const preview=async (prompt:string)=>{
    type(findByLabel(render(),"Natural-language plan prompt"),prompt);
    await click(findButton(render(),"Generate Plan"));
    return findButton(render(),"Run");
  };
  const old=await preview("Draw a box 4 × 3 × 2 m");
  const fresh=await preview("Draw a box 5 × 3 × 2 m");
  click(old);
  expect(cancelOld).toHaveBeenCalledOnce();
  expect(confirmOld).not.toHaveBeenCalled();
  expect(confirmNew).not.toHaveBeenCalled();
  click(fresh);
  expect(confirmNew).toHaveBeenCalledOnce();
  expect(onRunCommand).not.toHaveBeenCalled();
});

const panelText=(tree:unknown)=>all(tree).flatMap(n=>[n.props?.children]).flat().filter(s=>typeof s==="string");

it.each([
  ["en","Draw a box -4 × 3 × 2 m","Box width, depth and height must each be greater than zero."],
  ["zh-CN","创建一个长方体，宽4米，进深3米，高0米","长方体的宽、进深和高都必须大于 0。"],
  ["en","Draw a box 4 × 3 × 2","Enter all three dimensions with units."],
  ["zh-CN","创建一个长方体，宽4米，进深3米","请提供三个带单位的尺寸。"],
] as const)("explains an invalid Box without offering Run: %s %s",async(language,prompt,expected)=>{
  const zh=language==="zh-CN",prepareExactBoxV2=vi.fn(),onRunCommand=vi.fn();
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},language,prepareExactBoxV2,onRunCommand});}
  type(findByLabel(render(),zh?"自然语言规划描述":"Natural-language plan prompt"),prompt);
  await click(findButton(render(),zh?"规划生成 Plan":"Generate Plan"));
  const view=render(),run=findButton(view,zh?"应用到场景 Run":"Run");
  expect(panelText(view)).toContain(expected);
  expect(findByLabel(view,zh?"命令脚本（可编辑）":"Command script (editable)").props?.value).toBe("");
  expect(run.props?.disabled).toBe(true);
  click(run);
  for(const fn of [prepareExactBoxV2,onRunCommand,generateTomoAiPlan,planTomoAiLocal])expect(fn).not.toHaveBeenCalled();
});

it("discards an expired host lease with a replanning instruction, never a manual fallback",async()=>{
  const onRunCommand=vi.fn(),confirm=vi.fn(async()=>"expired" as const);
  const prepareExactBoxV2=vi.fn(()=>({confirm,cancel:vi.fn()}));
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareExactBoxV2});}
  type(findByLabel(render(),"Natural-language plan prompt"),"Draw a box 4 × 3 × 2 m");
  await click(findButton(render(),"Generate Plan"));click(findButton(render(),"Run"));await Promise.resolve();await Promise.resolve();
  expect(panelText(render())).toContain("This exact plan expired. Generate a new plan for the current project.");
  expect(findButton(render(),"Run").props?.disabled).toBe(true);expect(onRunCommand).not.toHaveBeenCalled();
});

it.each([false,true])("fails closed with an unavailable V2 Box regardless of project lock (%s)",async locked=>{
  const onRunCommand=vi.fn();
  const prepareExactBoxV2=vi.fn(()=>undefined);
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareExactBoxV2,exactProjectLocked:()=>locked});}
  type(findByLabel(render(),"Natural-language plan prompt"),"Draw a box 4 × 3 × 2 m");
  await click(findButton(render(),"Generate Plan"));
  expect(prepareExactBoxV2).toHaveBeenCalledWith({unit:"m",width:4,depth:3,height:2});
  expect(panelText(render())).toContain("Exact Box is unavailable for this preview. No model was created.");
  expect(findByLabel(render(),"Command script (editable)").props?.value).toBe("");
  expect(findButton(render(),"Run").props?.disabled).toBe(true);
  click(findButton(render(),"Run"));
  expect(onRunCommand).not.toHaveBeenCalled();
});

it.each(["text","Escape"])("cancels a pending real V2 lease on %s without reporting a late success",async mode=>{
  const target=new EventTarget();
  vi.stubGlobal("window",target);
  try {
    let settle!:()=>void;
    const execute=vi.fn(async (_raw:string, authorized:()=>boolean)=>{
      await new Promise<void>(resolve=>settle=resolve);
      return authorized()?"published":undefined;
    });
    const prepareExactBoxV2=vi.fn((metres:AiExactBoxMetresV2)=>prepareExactAiActionV2(metres,execute,()=>true,()=>true));
    const onRunCommand=vi.fn();
    function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareExactBoxV2});}
    type(findByLabel(render(),"Natural-language plan prompt"),"Draw a box 4 × 3 × 2 m");
    await click(findButton(render(),"Generate Plan"));
    const run=findButton(render(),"Run");
    hooks.flushEffects();
    click(run);click(run);
    expect(execute).toHaveBeenCalledOnce();
    const authorized=execute.mock.calls[0][1];
    expect(authorized()).toBe(true);
    if(mode==="text") type(findByLabel(render(),"Natural-language plan prompt"),"Draw a box 5 × 3 × 2 m");
    else target.dispatchEvent(Object.assign(new Event("keydown"),{key:"Escape"}));
    expect(authorized()).toBe(false);
    settle();
    await Promise.resolve();await Promise.resolve();
    expect(panelText(render())).not.toContain("Exact Box created. Undo is available.");
    expect(panelText(render())).not.toContain("Creating exact Box…");
    expect(onRunCommand).not.toHaveBeenCalled();
  } finally {vi.unstubAllGlobals();}
});

it("keeps generated, unregistered model programs informational and never recycles them as manual scripts",async()=>{
  const onRunCommand=vi.fn();
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand});}
  type(findByLabel(render(),"Natural-language plan prompt"),"build a six-floor twisted tower");
  await click(findButton(render(),"Generate Plan"));
  const proposal=render();
  const readOnly=findByLabel(proposal,"AI model proposal (read-only)");
  expect(readOnly.props?.readOnly).toBe(true);
  expect(readOnly.props?.value).toMatch(/Tower|Rectangle|Extrude/i);
  expect(findButton(proposal,"Run").props?.disabled).toBe(true);
  type(readOnly,"Box Width=5 Depth=4 Height=3");
  click(findButton(proposal,"Run"));
  expect(onRunCommand).not.toHaveBeenCalled();
  click(findButton(render(),"New manual script"));
  expect(findByLabel(render(),"Command script (editable)").props?.value).toBe("");
  type(findByLabel(render(),"Command script (editable)"),"ZoomExtents");
  click(findButton(render(),"Run"));
  expect(onRunCommand).toHaveBeenCalledTimes(1);
  expect(onRunCommand).toHaveBeenCalledWith("ZoomExtents");
});

it("binds command-line AI aliases to the same read-only proposal boundary",()=>{
  const onRunCommand=vi.fn();
  const props={open:true,onClose:()=>{},onRunCommand,promptSignal:{
    seq:1,prompt:"build a six-floor twisted tower",session:{},
  }};
  hooks.render();
  TomoAIPanel(props);
  hooks.flushEffects(); // Explicitly deliver the CLI prompt signal effect.
  hooks.render();
  const preview=TomoAIPanel(props);
  expect(findByLabel(preview,"AI model proposal (read-only)").props?.value).toMatch(/Tower|Rectangle|Extrude/i);
  const run=findButton(preview,"Run");
  expect(run.props?.disabled).toBe(true);
  click(run);
  expect(onRunCommand).not.toHaveBeenCalled();
});

function cadGuardFixture656(exactOnly:boolean){
  const source=[0,"SECTION",2,"HEADER",9,"$INSUNITS",70,4,0,"ENDSEC",0,"SECTION",2,"ENTITIES",
    0,"LWPOLYLINE",5,"S1",8,"Plan",90,4,70,1,10,0,20,0,10,6000,20,0,10,6000,20,4000,10,0,20,4000,
    0,"ENDSEC",0,"EOF"].join("\n");
  const doc=parseDxfText(source);
  const imported=allocateCadIds(cadDocumentToScene(doc,{}),[]);
  const store=new DocumentStore<null>();
  store.commit({sceneCurves:imported.curves},()=>null,()=>{},"update");
  const batch=captureCadDrawingBatch(store.session,"synthetic-656.dxf",doc,{},imported);
  const curveIds=[imported.curves[0]!.id!];
  const read=()=>({session:store.session,revision:store.revision,batch,curveIds,
    sceneCurves:store.getSnapshot().sceneCurves,unavailable:new Set<string>()});
  const publish=vi.fn((mesh:TriMeshData)=>store.commit({sceneMeshes:[{...mesh,id:"cad-legacy"}]},()=>null,()=>{}));
  const prepareDrawing=vi.fn((height:string)=>prepareDrawingExtrusion(height,read,publish,{exactOnly}));
  return {store,prepareDrawing,publish};
}

it.each(["panel","alias"] as const)("CAD guard on frozen Box: no legacy preview or commit in exact mode (%s)",async entry=>{
  const {store,prepareDrawing,publish}=cadGuardFixture656(true), revision=store.revision;
  const prompt="model from selected DXF contour",onRunCommand=vi.fn();
  const props={open:true,onClose:()=>{},onRunCommand,prepareDrawing,
    ...(entry==="alias"?{promptSignal:{seq:1,prompt,session:store.session}}:{})};
  function render(){hooks.render();return TomoAIPanel(props);}
  if(entry==="alias"){render();hooks.flushEffects();}
  else{type(findByLabel(render(),"Natural-language plan prompt"),prompt);await click(findButton(render(),"Generate Plan"));}
  const view=render();
  expect(prepareDrawing).toHaveBeenCalledWith("");
  expect(findByLabel(view,"Local drawing evidence")).toBeDefined();
  // Attempt the real legacy write controls if an overlooked route exposes them.
  const height=findByLabel(view,"Extrusion height (unit required)");
  if(height){
    type(height,"3 m");
    await click(findButton(render(),"Validate and preview extrusion"));
    click(findButton(render(),"Confirm extrusion"));
  }
  expect(publish).not.toHaveBeenCalled();
  expect(height).toBeUndefined();
  expect(findButton(view,"Validate and preview extrusion")).toBeUndefined();
  expect(findButton(view,"Confirm extrusion")).toBeUndefined();
  expect(prepareDrawing("3 m")).toMatchObject({kind:"read-only",evidence:{sourceRecord:1,metreScale:.001}});
  expect(onRunCommand).not.toHaveBeenCalled();
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
  expect(store.revision).toBe(revision);
  expect(store.hasHistory).toBe(false);
});

it("CAD guard on frozen Box: the same default-off CAD path can still explicitly publish once",async()=>{
  const {store,prepareDrawing,publish}=cadGuardFixture656(false),onRunCommand=vi.fn();
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareDrawing});}
  type(findByLabel(render(),"Natural-language plan prompt"),"model from selected DXF contour");
  await click(findButton(render(),"Generate Plan"));
  type(findByLabel(render(),"Extrusion height (unit required)"),"3 m");
  await click(findButton(render(),"Validate and preview extrusion"));
  expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
  const run=findButton(render(),"Confirm extrusion");click(run);click(run);
  expect(publish).toHaveBeenCalledTimes(1);
  expect(store.getSnapshot().sceneMeshes).toHaveLength(1);
  expect(store.getSnapshot().sceneMeshes[0].id).toBe("cad-legacy");
  expect(store.undo(()=>null,()=>{})).toBe(true);
  expect(store.getSnapshot().sceneMeshes).toHaveLength(0);
  expect(onRunCommand).not.toHaveBeenCalled();
});

function moveGuardFixture656(target:"loose"|"block",exactOnly:boolean) {
  const id="selected-656", peerId="unselected-same-name";
  const box=(id:string,x:number)=>({...makeBox(2,1,3,{x,y:0,z:1.5}), id,name:"Same name",layer:"Default",
    normals:makeBox(2,1,3,{x,y:0,z:1.5}).normals.map(([a,b,c])=>[a||0,b||0,c||0] as [number,number,number])});
  const meshes=[box(peerId,0),box(id,8)];
  const blocks:BlockScene["blocks"]=target==="block"?[{name:"Synthetic block",basePoint:[0,0,0],
    curves:[],meshes:[box("definition-slot",0)]}]:[];
  let instances:BlockScene["blockInstances"]=target==="block"?
    [{id:"owner-656",blockName:"Synthetic block",objectIds:[id],insertion:[8,0,0],scale:1,angleDeg:0}]:[];
  let meshIds=[id];
  const curveIds:readonly string[]=[];
  const capture=()=>({instances:structuredClone(instances),meshIds:[...meshIds]});
  const restore=(frame:ReturnType<typeof capture>)=>{instances=frame.instances;meshIds=frame.meshIds;};
  const store=new DocumentStore<ReturnType<typeof capture>>();
  store.commit({sceneMeshes:meshes},capture,()=>{},"update");
  const read=()=>{
    const snap=store.getSnapshot();
    return {session:store.session,revision:store.revision,meshIds,curveIds,unavailable:new Set<string>(),
      historyLinks:new Map<string,string>(),
      scene:{sceneMeshes:snap.sceneMeshes,sceneCurves:snap.sceneCurves,blocks,blockInstances:instances},
      loose:{layers:[{name:"Default",color:[50,50,50]}],groups:[],previews:[]} as Pick<MeshTargetScope,"layers"|"groups"|"previews">};
  };
  const publish=vi.fn((patch:Pick<BlockScene,"sceneMeshes">&Partial<Pick<BlockScene,"blockInstances">>)=>
    store.commit(patch,capture,()=>{if(patch.blockInstances) instances=patch.blockInstances;}));
  const readForMove=vi.fn(read);
  const prepareMove=vi.fn((prompt:string)=>prepareSelectedMove(prompt,readForMove,publish,{exactOnly}));
  return {id,peerId,store,read,readForMove,prepareMove,publish,capture,restore};
}

const moveDefaultPrompt="Move the selected object by 250 mm along Z";
const moveBlockPrompt="Move the selected block by 450 mm along Z";
const moveExactMessage="Moving objects or blocks is not supported in the exact AI pilot. No change was made.";

it.each(["loose","block"] as const)("Move guard on frozen Box: exact mode cannot publish a %s via the real Panel and store",async target=>{
  const f=moveGuardFixture656(target,true),revision=f.store.revision,before=f.read().scene;
  const onRunCommand=vi.fn();
  const options={open:true,onClose:()=>{},onRunCommand,prepareMove:f.prepareMove,exactOnlyPilot:true,
    selectedCount:1,eligibleBlock:selectedMoveLabel(f.read())};
  function render(){hooks.render();return TomoAIPanel(options);}
  if(target==="block"){
    const shortcut=findButton(render(),"Preview Z");
    if(shortcut){
      click(shortcut);
      const confirmation=findButton(render(),"Confirm Move");
      if(confirmation) click(confirmation);
    }
  }else{
    type(findByLabel(render(),"Natural-language plan prompt"),moveDefaultPrompt);
    await click(findButton(render(),"Generate Plan"));
    const confirmation=findButton(render(),"Confirm Move");
    if(confirmation) click(confirmation);
  }
  expect(f.publish).not.toHaveBeenCalled();
  expect(f.prepareMove).not.toHaveBeenCalled();
  expect(findButton(render(),"Confirm Move")).toBeUndefined();
  if(target==="loose") expect(all(render()).some(n=>n.props?.children===moveExactMessage)).toBe(true);
  expect(f.prepareMove(target==="block"?moveBlockPrompt:moveDefaultPrompt)).toBeNull();
  expect(f.readForMove).not.toHaveBeenCalled();
  expect(f.read().scene).toEqual(before);
  expect(f.read().meshIds).toEqual([f.id]);
  expect(f.store.revision).toBe(revision);
  expect(f.store.hasHistory).toBe(false);
  expect(onRunCommand).not.toHaveBeenCalled();
});

it("Move guard on frozen Box: exact-mode TomoAI alias explains refusal without staging a Move",()=>{
  const f=moveGuardFixture656("block",true),onRunCommand=vi.fn();
  const options={open:true,onClose:()=>{},onRunCommand,prepareMove:f.prepareMove,exactOnlyPilot:true,
    promptSignal:{seq:1,prompt:moveBlockPrompt,session:f.store.session}};
  function render(){hooks.render();return TomoAIPanel(options);}
  render();hooks.flushEffects();
  expect(all(render()).some(n=>n.props?.children===moveExactMessage)).toBe(true);
  expect(f.prepareMove).not.toHaveBeenCalled();
  expect(f.publish).not.toHaveBeenCalled();
  expect(onRunCommand).not.toHaveBeenCalled();
});

it.each(["loose","block"] as const)("Move guard on frozen Box: default-off moves the original selected %s only and undoes exactly",async target=>{
  const f=moveGuardFixture656(target,false),before=f.read().scene,rev=f.store.revision;
  const options={open:true,onClose:()=>{},onRunCommand:vi.fn(),prepareMove:f.prepareMove,
    selectedCount:1,eligibleBlock:selectedMoveLabel(f.read())};
  function render(){hooks.render();return TomoAIPanel(options);}
  if(target==="block") click(findButton(render(),"Preview Z"));
  else{
    type(findByLabel(render(),"Natural-language plan prompt"),moveDefaultPrompt);
    await click(findButton(render(),"Generate Plan"));
  }
  expect(f.store.revision).toBe(rev);
  expect(f.publish).not.toHaveBeenCalled();
  const confirmation=findButton(render(),"Confirm Move");click(confirmation);click(confirmation);
  expect(f.publish).toHaveBeenCalledTimes(1);
  const moved=f.read().scene;
  expect(f.read().meshIds).toEqual([f.id]);
  expect(moved.sceneMeshes[0]).toBe(before.sceneMeshes[0]);
  expect(moved.sceneMeshes[0]!.id).toBe(f.peerId);
  expect(moved.sceneMeshes[1]!.id).toBe(f.id);
  const delta=target==="block"?.45:.25;
  expect(moved.sceneMeshes[1]!.positions[0]![2]-before.sceneMeshes[1]!.positions[0]![2]).toBeCloseTo(delta);
  if(target==="block") expect(moved.blockInstances[0]!.insertion).toEqual([8,0,delta]);
  expect(f.store.undo(f.capture,f.restore)).toBe(true);
  expect(f.read().scene).toEqual(before);
  expect(f.read().meshIds).toEqual([f.id]);
  expect(f.store.undo(f.capture,f.restore)).toBe(false);
});

const extrusionProfile={
  id:"profile-l",kind:"Polyline" as const,closed:true,points:
    [[10,20],[16,20],[16,23],[13,23],[13,26],[10,26]].map(([x,y])=>({x,y,z:13.2})),
};
function extrudeSelection(){
  return {session:{},revision:7,ownerIds:[extrusionProfile.id],
    contour:{source:extrusionProfile,standalone:true,writable:true}};
}
const extrusionPrompt=(sign:string)=>`Extrude the selected closed profile by ${sign}0.15 m along world Z`;

it.each(["+","-"])("routes a selected exact extrusion (%s) to the receipt, not the command interpreter",async sign=>{
  const onRunCommand=vi.fn(),confirm=vi.fn(()=>true),selection=extrudeSelection();
  const prepareExactExtrusion=vi.fn(async()=>({confirm,cancel:vi.fn()}));
  const props={open:true,onClose:()=>{},onRunCommand,readExactExtrudeSelection:()=>selection,prepareExactExtrusion};
  function render(){hooks.render();return TomoAIPanel(props);}
  type(findByLabel(render(),"Natural-language plan prompt"),extrusionPrompt(sign));
  await click(findButton(render(),"Generate Plan"));
  expect(prepareExactExtrusion).toHaveBeenCalledWith({profileId:extrusionProfile.id,height:sign==="+"?.15:-.15});
  const preview=render();
  expect(findByLabel(preview,"Command script (editable)").props?.readOnly).toBe(true);
  const run=findButton(preview,"Run");
  click(run);
  click(run);
  expect(confirm).toHaveBeenCalledTimes(1);
  expect(onRunCommand).not.toHaveBeenCalled();
});
it("asks for one profile and explicit signed world Z without handing the request to an ordinary macro",async()=>{
  const onRunCommand=vi.fn(),prepareExactExtrusion=vi.fn(),selection=extrudeSelection();
  selection.ownerIds.push("other-object");
  const props={open:true,onClose:()=>{},onRunCommand,readExactExtrudeSelection:()=>selection,prepareExactExtrusion};
  function render(){hooks.render();return TomoAIPanel(props);}
  for(const prompt of [extrusionPrompt("+"),"Extrude the selected closed profile by 0.15 m"]) {
    type(findByLabel(render(),"Natural-language plan prompt"),prompt);
    await click(findButton(render(),"Generate Plan"));
    const current=render();
    expect(findButton(current,"Run").props?.disabled).toBe(true);
    expect(findByLabel(current,"Command script (editable)").props?.value).toBe("");
  }
  expect(prepareExactExtrusion).not.toHaveBeenCalled();
  expect(onRunCommand).not.toHaveBeenCalled();
});
it("cancels a pending exact extrusion preview if the same selected ID points to a replacement source",async()=>{
  let selection=extrudeSelection();
  let finish!:(r:{confirm:()=>boolean;cancel:()=>void})=>void;
  const confirm=vi.fn(()=>true),cancel=vi.fn(),onRunCommand=vi.fn();
  const prepareExactExtrusion=vi.fn(()=>new Promise<{confirm:()=>boolean;cancel:()=>void}>(resolve=>{finish=resolve;}));
  const props={open:true,onClose:()=>{},onRunCommand,readExactExtrudeSelection:()=>selection,prepareExactExtrusion};
  function render(){hooks.render();return TomoAIPanel(props);}
  type(findByLabel(render(),"Natural-language plan prompt"),extrusionPrompt("-"));
  await click(findButton(render(),"Generate Plan"));
  selection={...selection,contour:{...selection.contour,source:{...selection.contour.source}}};
  finish({confirm,cancel});
  await Promise.resolve();
  expect(cancel).toHaveBeenCalledTimes(1);
  expect(confirm).not.toHaveBeenCalled();
  expect(findButton(render(),"Run").props?.disabled).toBe(true);
  expect(onRunCommand).not.toHaveBeenCalled();
});

it("keeps unavailable exact extrusion local without a provider key, even for a configured provider",async()=>{
  const onRunCommand=vi.fn(),request=vi.fn(),requestConsent=vi.fn();
  vi.stubGlobal("localStorage",{
    getItem:(key:string)=>key==="tomo3d.tomoAi.providerConfig"
      ? JSON.stringify({provider:"openai",baseUrl:"https://synthetic.invalid",model:"synthetic"}) : null,
    setItem:()=>{},removeItem:()=>{},
  });
  vi.stubGlobal("fetch",request);
  vi.stubGlobal("window",{confirm:requestConsent});
  try{
    function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand});}
    type(findByLabel(render(),"Natural-language plan prompt"),extrusionPrompt("-"));
    await click(findButton(render(),"Generate Plan"));
    const view=render();
    expect(all(view).some(n=>n.props?.children==="Exact extrusion is unavailable for this preview. No model was created.")).toBe(true);
    expect(findButton(view,"Run").props?.disabled).toBe(true);
    expect(findByLabel(view,"Command script (editable)").props?.value).toBe("");
    expect(request).not.toHaveBeenCalled();
    expect(requestConsent).not.toHaveBeenCalled();
    expect(onRunCommand).not.toHaveBeenCalled();
  } finally {vi.unstubAllGlobals();}
});

it("binds the typed TomoAI extrusion alias to the same local leased receipt",async()=>{
  const selection=extrudeSelection(),confirm=vi.fn(()=>true),onRunCommand=vi.fn();
  const prepareExactExtrusion=vi.fn(async()=>({confirm,cancel:vi.fn()}));
  const props={open:true,onClose:()=>{},onRunCommand,readExactExtrudeSelection:()=>selection,prepareExactExtrusion,
    promptSignal:{seq:1,prompt:extrusionPrompt("-"),session:selection.session}};
  function render(){hooks.render();return TomoAIPanel(props);}
  render();hooks.flushEffects();await Promise.resolve();
  expect(prepareExactExtrusion).toHaveBeenCalledWith({profileId:extrusionProfile.id,height:-.15});
  click(findButton(render(),"Run"));
  expect(confirm).toHaveBeenCalledTimes(1);
  expect(onRunCommand).not.toHaveBeenCalled();
});

it("awaits one typed v2 Box, and refuses manual script in a locked project",async()=>{
  let settle!:(outcome:"published")=>void;
  const cancel=vi.fn(),confirm=vi.fn(()=>new Promise<"published">(resolve=>settle=resolve));
  const prepareExactBoxV2=vi.fn(()=>({cancel,confirm}));
  const onRunCommand=vi.fn();
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,prepareExactBoxV2,exactProjectLocked:()=>true});}
  type(findByLabel(render(),"Natural-language plan prompt"),"Draw a box 4000 × 3000 × 2000 mm");
  await click(findButton(render(),"Generate Plan"));
  expect(prepareExactBoxV2).toHaveBeenCalledTimes(1);
  expect(prepareExactBoxV2).toHaveBeenCalledWith({unit:"m",width:4,depth:3,height:2});
  const run=findButton(render(),"Run");
  click(run);click(run);
  const text=(tree:unknown)=>all(tree).flatMap(n=>[n.props?.children]).flat().filter(s=>typeof s==="string");
  expect(text(render())).toContain("Creating exact Box…");
  expect(text(render())).not.toContain("Exact Box created. Undo is available.");
  expect(confirm).toHaveBeenCalledTimes(1);
  settle("published");await Promise.resolve();
  expect(text(render())).toContain("Exact Box created. Undo is available.");
  type(findByLabel(render(),"Command script (editable)"),"Box Width=4 Depth=3 Height=2");
  click(findButton(render(),"Run"));
  expect(onRunCommand).not.toHaveBeenCalled();
  expect(text(render())).toContain("Manual AI scripts are unavailable in an exact project. Use a supported exact action.");
});


const exactPlannerUnavailable="Native AI planning is unavailable for this exact project. No plan was applied.";

it.each(["Generate Plan","alias"] as const)("refuses exact %s before legacy or online planning",async entry=>{
  const prompt="build a six-floor twisted tower",onRunCommand=vi.fn();
  const request=vi.fn(async()=>{throw Error("No provider should be involved");});
  const consent=vi.fn(()=>true);
  vi.stubGlobal("fetch",request);
  vi.stubGlobal("window",{confirm:consent});
  vi.stubGlobal("localStorage",{
    getItem:(key:string)=>key===TOMO_AI_CONFIG_STORAGE_KEY?JSON.stringify({provider:"magpie",baseUrl:"https://example.invalid"}):null,
    setItem:vi.fn(),
  });
  const options={open:true,onClose:()=>{},onRunCommand,exactProjectLocked:()=>true,
    ...(entry==="alias"?{promptSignal:{seq:1,prompt,session:{}}}:{})};
  function render(){hooks.render();return TomoAIPanel(options);}
  try {
    if(entry==="alias"){render();hooks.flushEffects();}
    else{type(findByLabel(render(),"Natural-language plan prompt"),prompt);await click(findButton(render(),entry));}
    const view=render();
    expect(generateTomoAiPlan).not.toHaveBeenCalled();
    expect(planTomoAiLocal).not.toHaveBeenCalled();
    expect(consent).not.toHaveBeenCalled();
    expect(request).not.toHaveBeenCalled();
    expect(panelText(view)).toContain(exactPlannerUnavailable);
    expect(findByLabel(view,"Command script (editable)").props?.value).toBe("");
    expect(findButton(view,"Run").props?.disabled).toBe(true);
    expect(onRunCommand).not.toHaveBeenCalled();
  } finally {vi.unstubAllGlobals();}
});

it.each([moveDefaultPrompt,"model from selected DXF contour"])("does not stage an ordinary preview from exact Generate: %s",async prompt=>{
  const prepareMove=vi.fn(),prepareDrawing=vi.fn(),onRunCommand=vi.fn();
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,
    exactProjectLocked:()=>true,prepareMove,prepareDrawing});}
  type(findByLabel(render(),"Natural-language plan prompt"),prompt);
  await click(findButton(render(),"Generate Plan"));
  expect(prepareMove).not.toHaveBeenCalled();
  expect(prepareDrawing).not.toHaveBeenCalled();
  expect(onRunCommand).not.toHaveBeenCalled();
  expect(panelText(render())).toContain(exactPlannerUnavailable);
});

it.each(["move","drawing"] as const)("cancels an ordinary %s confirmation if exact mode takes ownership",async kind=>{
  let locked=false;
  const move=moveGuardFixture656("loose",false),drawing=cadGuardFixture656(false);
  const store=kind==="move"?move.store:drawing.store,revision=store.revision;
  const onRunCommand=vi.fn();
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,
    exactProjectLocked:()=>locked,prepareMove:move.prepareMove,prepareDrawing:drawing.prepareDrawing});}
  type(findByLabel(render(),"Natural-language plan prompt"),
    kind==="move"?moveDefaultPrompt:"model from selected DXF contour");
  await click(findButton(render(),"Generate Plan"));
  if(kind==="drawing"){
    type(findByLabel(render(),"Extrusion height (unit required)"),"3 m");
    await click(findButton(render(),"Validate and preview extrusion"));
  }
  const confirmation=findButton(render(),kind==="move"?"Confirm Move":"Confirm extrusion");
  expect(confirmation).toBeDefined();
  locked=true;
  await click(confirmation);
  expect(store.revision).toBe(revision);
  expect(move.publish).not.toHaveBeenCalled();
  expect(drawing.publish).not.toHaveBeenCalled();
  expect(onRunCommand).not.toHaveBeenCalled();
  expect(panelText(render())).toContain(exactPlannerUnavailable);
});

it("drops an ordinary provider result after exact mode takes ownership",async()=>{
  let locked=false,finish!:()=>void;
  const request=vi.fn(()=>new Promise(resolve=>{
    finish=()=>resolve({ok:true,json:async()=>({choices:[{message:{content:"Box 99 99 99"}}]})});
  }));
  vi.stubGlobal("fetch",request);
  vi.stubGlobal("window",{confirm:()=>true});
  vi.stubGlobal("localStorage",{
    getItem:(key:string)=>key===TOMO_AI_CONFIG_STORAGE_KEY?JSON.stringify({provider:"magpie",baseUrl:"https://example.invalid"}):null,
    setItem:vi.fn(),
  });
  const onRunCommand=vi.fn();
  function render(){hooks.render();return TomoAIPanel({open:true,onClose:()=>{},onRunCommand,exactProjectLocked:()=>locked});}
  try {
    type(findByLabel(render(),"Natural-language plan prompt"),"build a six-floor twisted tower");
    click(findButton(render(),"Generate Plan"));
    expect(request).toHaveBeenCalledOnce();
    locked=true;
    finish();
    await vi.waitFor(()=>expect(panelText(render())).toContain(exactPlannerUnavailable));
    const view=render();
    expect(panelText(view)).toContain(exactPlannerUnavailable);
    expect(findByLabel(view,"Command script (editable)").props?.value).toBe("");
    expect(findButton(view,"Run").props?.disabled).toBe(true);
    expect(onRunCommand).not.toHaveBeenCalled();
  } finally {vi.unstubAllGlobals();}
});
