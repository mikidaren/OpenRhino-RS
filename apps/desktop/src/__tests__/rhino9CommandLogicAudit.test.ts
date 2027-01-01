import {describe,expect,it,vi} from "vitest";
import type {InteractiveSessionState} from "../types/blueprint";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {findCommandSpec} from "../rhino/commands";
import {leftToolbarCatalogPartA} from "../rhino/leftToolbarCatalogPartA";
import {leftToolbarCatalogPartB} from "../rhino/leftToolbarCatalogPartB";
import {leftToolbarCommand} from "../rhino/leftToolbarDispatch";
import {LEFT_TOOLS_AVAILABLE_COMMANDS,isRibbonCommandPlanned} from "../rhino/ribbonAvailability";
import {exactPointDefinitionV2} from "../app/exactPointCatalogV2";
import {startPlaneV2,startPlane3PointV2,startPlaneVerticalV2,startSrfPtV2} from "../app/planeExactPointCommandsV2";
import {createExactSurfacePickToolV2} from "../app/exactSurfacePickToolV2";
import {createExactCurveConstructionV2} from "../app/exactCurveConstructionV2";
import {createOrderedExactEditV2,type EditHit} from "../app/orderedExactEditV2";
import {prepareExactBooleanV2} from "../app/exactBooleanV2";
import {createOrderedBooleanV2} from "../app/orderedBooleanV2";
import {createExactRevolveToolV2} from "../app/exactRevolveToolV2";
import {isExactToolbarArgumentCommandV2} from "../app/exactAppSessionV2";
import {isExactSolidFeatureV2} from "../app/exactSolidFeatureV2";
import type {KernelCurveRenderCacheV2,KernelDisplayPlacementV2} from "../app/kernelReadProjectionV2";

const xyFrame:KernelDisplayPlacementV2={
  origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1},
};
const lease={documentId:"audit-doc",revision:1};
const hit=(id:string,kind:EditHit["kind"]="curve"):EditHit=>({id,kind,owns:()=>true});
const curvePick=(entityId:string)=>({kind:"curve" as const,entityId,documentId:lease.documentId,revision:lease.revision});
const lineCache=(entityId:string):KernelCurveRenderCacheV2=>
  ({entityId,representation:"line",placement:xyFrame,positions:[[0,0,0],[4,0,0]]} as KernelCurveRenderCacheV2);

describe("Rhino 9 command interaction logic audit (RHINO9-COMMAND-INTERACTION-SPEC.md)",()=>{
  it("keeps Left Tools and Top Ribbon availability strictly truthful",()=>{
    const groups=[...leftToolbarCatalogPartA,...leftToolbarCatalogPartB];
    for(const group of groups){
      for(const item of group.items){
        const cmd=leftToolbarCommand(item);
        if(!cmd)continue;
        const firstToken=cmd.split(/\s+/)[0];
        expect(findCommandSpec(firstToken,undefined,{authority:"exactV2"}),item.id).not.toBeNull();
        expect(LEFT_TOOLS_AVAILABLE_COMMANDS.has(firstToken),item.id).toBe(true);
      }
    }
    const planned:readonly [tab:"Curve"|"Surface"|"Solid"|"SubD",cmd:string][]=[
      ["SubD","SubDTorus"],["SubD","SubDCone"],["SubD","SubDSweep1"],
    ];
    for(const [tab,cmd] of planned){
      expect(isRibbonCommandPlanned(tab,cmd,true),`${tab}/${cmd}`).toBe(true);
    }
    for(const name of ["SubDPlane","SubDBox","SubDSphere","SubDCylinder","SubDLoft","SubDRevolve","MultiPipe","OffsetSubD","ToNURBS"])expect(isRibbonCommandPlanned("SubD",name,true),name).toBe(false);
    for(const name of ["PointsOn","PointsOff","EditPtOn","InsertControlPoint","RemoveControlPoint","CageEdit"])expect(LEFT_TOOLS_AVAILABLE_COMMANDS.has(name),name).toBe(true);
    for(const name of ["FilletSrf","BlendSrf","Patch","NetworkSrf","Rebuild","ChangeDegree","MatchSrf","MergeSrf"]){
      expect(isRibbonCommandPlanned("Surface",name,true),`Surface/${name}`).toBe(false);
    }
    for(const name of ["Ellipse","Helix","Spiral","Rebuild","Pipe"])expect(isRibbonCommandPlanned("Curve",name,true)).toBe(false);
    expect(isRibbonCommandPlanned("Surface","OffsetSrf",true)).toBe(false);
    for(const name of ["Inset","Torus","Ellipsoid","Pyramid","Tube","Pipe"])expect(isRibbonCommandPlanned("Solid",name,true)).toBe(false);
  });

  it("§2 2D Draw: every enabled primitive/curve exposes an interactive point definition",()=>{
    for(const name of ["Point","Points","Polyline","Curve","InterpCrv","Circle","CircleDiameter","Circle3Pt","Arc","Ellipse","Helix","Spiral","Rectangle","Polygon"]){
      const def=exactPointDefinitionV2(name);
      expect(def,name).toBeDefined();
      const draft=def!.start("",{id:"audit-id",plane:WORLD_TOP_CPLANE,units:"m"});
      expect(draft,name).toBeDefined();
      expect(draft!.prompt.length,name).toBeGreaterThan(0);
      expect(typeof draft!.step,name).toBe("function");
    }
  });

  it("§2 Ellipse: previews both axes and prepares the native curve only after the third pick",()=>{
    const ellipse=exactPointDefinitionV2("Ellipse")!.start("",{id:"ellipse-audit",plane:WORLD_TOP_CPLANE,units:"m"})!;
    const center=ellipse.step({kind:"point",point:[3,4,5]});
    if(!("step" in center))throw Error("The center pick must advance to the first axis.");
    const first=center.step({kind:"point",point:[5,4,5]});
    if(!("step" in first))throw Error("The first axis pick must advance to the second axis.");
    expect(first.preview?.([3,7,5])).toMatchObject({curves:[{closed:true}],dimensionLabel:"2 m × 3 m"});
    expect(first.step({kind:"point",point:[3,7,5]})).toMatchObject({prepareRequest:{
      type:"ellipse",bodyId:"ellipse-audit",radiusX:2,radiusY:3,
      frame:{origin:{x:3,y:4,z:5},normal:{x:0,y:0,z:1}},
    }});
  });

  it("§3 Redlines #1 & #10: Trim=cutters->target, Split=target->cutters, Offset waits for side click",async()=>{
    const makeOrdered=()=>{
      let s:InteractiveSessionState|null=null;
      const execute=vi.fn<(_lease:typeof lease,_cmd:unknown)=>Promise<{kind:string}>>(async()=>({kind:"published"}));
      const report=vi.fn();
      const tool=createOrderedExactEditV2({
        current:()=>lease,selected:()=>[],clear:()=>{},mint:()=>"out",
        session:()=>s,setSession:n=>{s=n;},execute,peek:async()=>undefined,paint:()=>{},report,
      });
      return {tool,execute,report,session:()=>s};
    };

    const trim=makeOrdered();
    expect(trim.tool.start("Trim","","m",xyFrame)).toBe(true);
    expect(trim.report.mock.calls[trim.report.mock.calls.length-1]?.[1]).toMatch(/cutter/i);
    trim.tool.pick(hit("knife"));
    await trim.tool.finish();
    trim.tool.pick(hit("victim"),{x:2,y:0,z:0});
    await trim.tool.finish();
    expect(trim.execute).toHaveBeenCalledTimes(1);
    expect(trim.execute.mock.calls[0]?.[1]).toMatchObject({type:"curve_edit",edits:[{operation:"trim_picked",curve:"victim",cutters:["knife"]}]});

    const split=makeOrdered();
    expect(split.tool.start("Split","","m",xyFrame)).toBe(true);
    expect(split.report.mock.calls[split.report.mock.calls.length-1]?.[1]).toMatch(/split/i);
    split.tool.pick(hit("target"));
    await split.tool.finish();
    split.tool.pick(hit("knife"));
    await split.tool.finish();
    expect(split.execute).toHaveBeenCalledTimes(1);
    expect(split.execute.mock.calls[0]?.[1]).toMatchObject({type:"replace_exact",edit:{operation:"split_batch",targets:["target"],cutters:["knife"]}});

    const offset=makeOrdered();
    expect(offset.tool.start("Offset","","m",xyFrame)).toBe(true);
    offset.tool.pick(hit("line-1"));
    await offset.tool.finish();
    expect(offset.tool.text("2m")).toBe(true);
    expect(offset.execute).not.toHaveBeenCalled();
    offset.session()!.exactCurveConstruction!.point([2,3,0]);
    await vi.waitFor(()=>expect(offset.execute).toHaveBeenCalledTimes(1));
  });

  it("§4 Surface & Solid Creation: Plane, Plane3Point, PlaneVertical, SrfPt, PlanarSrf, Loft, Sweep1/2, Revolve, ExtrudeCrv",async()=>{
    const ctx={id:"srf",plane:WORLD_TOP_CPLANE,units:"m"} as const;
    const p1=startPlaneV2("",ctx)!.step({kind:"point",point:[0,0,0]});
    expect("step" in p1 && p1.step({kind:"point",point:[4,3,0]})).toHaveProperty("command.type","planar_srf_profile");

    const p3=startPlane3PointV2("",ctx)!.step({kind:"point",point:[0,0,0]});
    const p3b="step" in p3 && p3.step({kind:"point",point:[3,0,0]});
    expect(p3b && "step" in p3b && p3b.step({kind:"point",point:[3,2,0]})).toHaveProperty("command.type","planar_srf_profile");

    const pv=startPlaneVerticalV2("",ctx)!.step({kind:"point",point:[0,0,0]});
    const pvb="step" in pv && pv.step({kind:"point",point:[3,0,0]});
    expect(pvb && "step" in pvb && pvb.step({kind:"point",point:[3,0,2]})).toHaveProperty("command.type","planar_srf_profile");

    const s0=startSrfPtV2("",ctx)!.step({kind:"point",point:[0,0,0]});
    const s1="step" in s0 ? s0.step({kind:"point",point:[4,0,0]}) : s0;
    const s2="step" in s1 ? s1.step({kind:"point",point:[4,3,0]}) : s1;
    expect("step" in s2 && s2.step({kind:"finish"})).toHaveProperty("command.type","planar_srf_profile");
    expect("step" in s2 && s2.step({kind:"point",point:[0,3,2]})).toHaveProperty("command.type","loft_sections_payload");

    const prepare=vi.fn(async()=>({kind:"prepared" as const,command:{type:"import_brep",archive:"{}"}}));
    const execute=vi.fn(async()=>({kind:"published"}));
    const pickTool=createExactSurfacePickToolV2({current:()=>lease,prepare,execute,report:()=>{},mintId:()=>"s"});
    pickTool.start("PlanarSrf","","m",xyFrame);
    await pickTool.pick(curvePick("c1"));
    expect(await pickTool.finish()).toBe(true);
    expect(prepare).toHaveBeenCalledWith(lease,expect.objectContaining({type:"planar_srf_curves",curves:["c1"]}));

    pickTool.start("Loft","","m",xyFrame);
    await pickTool.pick(curvePick("a"));
    await pickTool.pick(curvePick("b"));
    expect(await pickTool.finish()).toBe(true);
    expect(prepare).toHaveBeenCalledWith(lease,expect.objectContaining({type:"loft_curves",sections:["a","b"]}));

    let revSession:InteractiveSessionState|null=null;
    const revTool=createExactRevolveToolV2({
      current:()=>lease,selected:()=>curvePick("prof"),resolve:h=>lineCache(h.entityId),
      session:()=>revSession,setSession:n=>{revSession=n;},prepare,execute,mintId:()=>"r",report:()=>{},
    });
    expect(revTool.start("","m",xyFrame)).toBe(true);
    revSession!.exactCurveConstruction!.point([0,0,0]);
    revSession!.exactCurveConstruction!.finish!();
    revSession!.exactCurveConstruction!.finish!();
    await vi.waitFor(()=>expect(prepare).toHaveBeenCalledWith(lease,expect.objectContaining({type:"revolve",axis:{x:0,y:0,z:1},radians:2*Math.PI})));

    let extSession:InteractiveSessionState|null=null;
    const extTool=createExactCurveConstructionV2({
      current:()=>lease,selected:()=>curvePick("c1"),resolve:h=>lineCache(h.entityId),
      session:()=>extSession,setSession:n=>{extSession=n;},prepare,execute,mintId:()=>"e",report:()=>{},
      extrudePreview:{confirm:async()=>({kind:"published"}),show(){},async retire(){},cancel(){},invalidate(){}},
    });
    extTool.start("ExtrudeCrv","","m",xyFrame);
    extSession!.exactCurveConstruction!.point([0,0,5]);
    await vi.waitFor(()=>expect(prepare).toHaveBeenCalledWith(lease,expect.objectContaining({type:"extrude_curve",distance:5})));
  });

  it("§5 Redline #5: BooleanDifference preserves base->cutter order; Revolve is no longer arg-trapped",async()=>{
    const authority={
      ...lease,
      entities:new Map([
        ["base",{kind:"body" as const,faceIds:new Set(["f1"])}],
        ["cutter",{kind:"body" as const,faceIds:new Set(["f2"])}],
      ]),
    };
    const prepared=prepareExactBooleanV2("BooleanDifference","",{
      ...lease,targets:[{kind:"body",bodyId:"base"},{kind:"body",bodyId:"cutter"}],
    },authority,()=>"out");
    expect(prepared).toMatchObject({kind:"ready",command:{type:"boolean_sets",operation:"difference",targets:["base"],tools:["cutter"]}});

    const execute=vi.fn(async()=>({kind:"published"}));
    const stageBoolean=vi.fn(()=>true);
    const boolTool=createOrderedBooleanV2({
      current:()=>lease,selected:()=>[],clear:()=>{},mint:()=>"out",
      session:()=>null,setSession:()=>{},peek:async()=>undefined,paint:()=>{},execute,stageBoolean,report:()=>{},
    });
    expect(boolTool.start("BooleanDifference","","m",xyFrame)).toBe(true);
    boolTool.pick(hit("base","body"));
    await boolTool.finish();
    boolTool.pick(hit("cutter","body"));
    await boolTool.finish();
    expect(stageBoolean).toHaveBeenCalledWith(expect.objectContaining({lease,command:{type:"boolean_sets",operation:"difference",targets:["base"],tools:["cutter"]}}));
    expect(execute).not.toHaveBeenCalled();

    for(const name of ["OffsetFace","MoveEdge","CutOpening","PushPull"]){
      expect(isExactToolbarArgumentCommandV2(name),name).toBe(true);
    }
    expect(isExactToolbarArgumentCommandV2("Revolve")).toBe(false);
    for(const name of ["FilletEdge","ChamferEdge","Shell","OffsetSolid"]){
      expect(isExactSolidFeatureV2(name),name).toBe(true);
    }
  });
});
