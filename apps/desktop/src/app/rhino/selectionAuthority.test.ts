import { describe, expect, it } from "vitest";
import { makeBox } from "../../core/geometry/meshBuilders";
import type { CurveData, TriMeshData } from "../../types/blueprint";
import type { LayerState } from "../types";
import type { ExactDocumentRegistry } from "./exactDocument";
import { captureMeshTargets, type MeshTargetScope } from "./meshTargets";
import { planPropertyScope } from "./propertyScope";
import { mixedSelName } from "./mixedSelName";
import { namedLayerTarget, stageCurrentLayerMove, type CurrentLayerScope } from "./currentLayerMove";

describe('All-or-nothing mesh write admission', () => {
  function scene():MeshTargetScope {
    return {session:{},revision:7,mixed:false,selectedMeshIds:["B"],
      sceneMeshes:["A","B","C"].map((id,x)=>({...makeBox(1,1,1,{x,y:0,z:0}),name:"same",id})),
      instances:[{objectIds:["A"]}],groups:[],history:new Map(),blocked:new Set(),layers:[],previews:[]};
  }
  it("captures one or multiple document targets without choosing for the caller",()=>{
    const s=scene();
    const request=captureMeshTargets(s)!;
    expect(request.picked).toEqual([s.sceneMeshes[1]]);
    expect(request.matches({...s,selectedMeshIds:["B"]})).toBe(true);
    expect(captureMeshTargets({...s,selectedMeshIds:["C","B"]})?.picked.map(m=>m.id)).toEqual(["B","C"]);
    expect(captureMeshTargets({...s,selectedMeshIds:["B","A"]})).toBeNull();
  });
  it("a single explicit target cannot be swapped, rebound or protected during lazy load",()=>{
    const s=scene(), request=captureMeshTargets(s)!;
    const b=s.sceneMeshes[1]!;
    for(const change of [
      {session:{}},{revision:8},{sceneMeshes:s.sceneMeshes.slice()},{selectedMeshIds:["C"]},
      {blocked:new Set(["B"])},{instances:[{objectIds:["B"]}]},{groups:[{ids:["B"]}]},
      {history:new Map([["C","B"]])},{history:new Map([["B","C"]])},{mixed:true},{previews:[b]},
      {layers:[{name:b.layer,color:[0,0,0] as [number,number,number],layerLocked:{meshIds:[],curveIds:[]}}]},
    ]) expect(request.matches({...s,...change})).toBe(false);
    s.sceneMeshes[1]={...b};
    expect(request.matches(s)).toBe(false);
  });
});

describe('Read-only property scope', () => {
  const box={id:"box"}, sphere={id:"sphere"}, curve={id:"arc"};
  const scene={meshes:[box,sphere],curves:[curve],selectedMeshIds:[],selectedCurveIds:["arc"],blockedMeshIds:[],blockedCurveIds:[]};
  it("What never appends a scene overview to valid curve detail",()=>{
    expect(planPropertyScope("What",scene)).toMatchObject({kind:"measure",meshes:[],curves:[curve]});
  });
  it.each(["Volume","Area","BoundingBox"] as const)("%s never falls back to an unselected solid from a curve pick",command=>{
    expect(planPropertyScope(command,scene)).toMatchObject({kind:"curvesUnsupported",curveCount:1});
  });
  it("reports only the selected solid and explicitly skips mixed-in curves for Area/Volume",()=>{
    for(const command of ["Area","Volume"] as const)
      expect(planPropertyScope(command,{...scene,selectedMeshIds:["sphere"]})).toMatchObject({
        kind:"measure",meshes:[sphere],excludedCurves:1,
      });
    expect(planPropertyScope("BoundingBox",{...scene,selectedMeshIds:["sphere"]})).toMatchObject({kind:"curvesUnsupported"});
    expect(planPropertyScope("What",{...scene,selectedMeshIds:["sphere"]})).toMatchObject({kind:"measure",meshes:[sphere],curves:[curve]});
  });
  it("does not authorize a scene-wide measurement from a stale or protected selection",()=>{
    expect(planPropertyScope("Volume",{...scene,selectedMeshIds:["missing","box"],blockedMeshIds:["box"],blockedCurveIds:["arc"]})).toMatchObject({kind:"unavailable"});
  });
  it("preserves explicit no-selection overview and scene mesh measurements",()=>{
    const none={...scene,selectedCurveIds:[]};
    expect(planPropertyScope("What",none)).toMatchObject({kind:"overview",meshCount:2,curveCount:1});
    expect(planPropertyScope("What",{...none,meshes:[]})).toMatchObject({kind:"overview",meshCount:0,curveCount:1});
    expect(planPropertyScope("Volume",none)).toMatchObject({kind:"measure",meshes:[box,sphere],curves:[]});
  });

  it("filters actual protected objects in a mixed selection without broadening it",()=>{
    expect(planPropertyScope("What",{...scene,selectedMeshIds:["box","sphere"],blockedMeshIds:["box"],blockedCurveIds:["arc"]})).toMatchObject({
      kind:"measure",meshes:[sphere],curves:[],
    });
    expect(planPropertyScope("Area",{...scene,selectedMeshIds:["box"],blockedMeshIds:["box"]})).toMatchObject({
      kind:"curvesUnsupported",
    });
  });
});

describe('Name resolution in mixed projects', () => {
  const exact={id:"body_A",name:"Roof",indices:[0,1,2]} as TriMeshData;
  const peer={id:"mesh_B",name:"Peer",indices:[0,1,2]} as TriMeshData;
  const owner={shellId:exact.id,archive:{version:"canonical",body:{shell:{id:exact.id}}},triangleFaceIds:["face"]} as NonNullable<ReturnType<ExactDocumentRegistry["get"]>>;
  const curve={id:"profile",name:"Elevation-L"} as CurveData;
  const scene={meshes:[exact,peer],curves:[curve],registry:{get:(id:string)=>id===exact.id?owner:undefined},
    layers:[{name:"Default"}],blockedMeshes:new Set<string>(),blockedCurves:new Set<string>()};
  it("resolves one exact name or durable display/owner ID, and ordinary scene names",()=>{
   expect(mixedSelName(scene,"roof")).toEqual({kind:"picked",meshIds:[exact.id],curveIds:[]});
   expect(mixedSelName(scene,"body_A")).toEqual(mixedSelName(scene,"roof"));
   expect(mixedSelName(scene,"Peer")).toEqual({kind:"picked",meshIds:[peer.id],curveIds:[]});
   expect(mixedSelName(scene,"Elevation-L")).toEqual({kind:"picked",meshIds:[],curveIds:[curve.id]});
  });
  it("never guesses across duplicate names, hidden targets or malformed ownership",()=>{
   expect(mixedSelName({...scene,meshes:[exact,{...peer,name:"Roof"}],blockedMeshes:new Set([peer.id])},"Roof").kind).toBe("ambiguous");
   expect(mixedSelName({...scene,blockedMeshes:new Set([exact.id])},"body_A").kind).toBe("blocked");
   expect(mixedSelName({...scene,layers:[{name:"Default",layerHidden:{}}]},"Roof").kind).toBe("blocked");
   expect(mixedSelName({...scene,layers:[{name:"Default",layerLocked:{}}]},"Peer").kind).toBe("blocked");
   expect(mixedSelName({...scene,meshes:[{...exact,canonicalDisplayOwner:"other"}]},"body_A").kind).toBe("blocked");
   expect(mixedSelName({...scene,meshes:[{...exact,canonicalDisplayOwner:"body_A"}],registry:{get:()=>undefined}},"body_A").kind).toBe("blocked");
   expect(mixedSelName({...scene,meshes:[{...exact,indices:[]}]},"body_A").kind).toBe("blocked");
   expect(mixedSelName({...scene,curves:[{...curve,id:exact.id}]},"Roof").kind).toBe("blocked");
  });
});

describe('One-patch layer relocation', () => {
  const layer = (name:string):LayerState => ({name, color:[1,2,3]});
  const line:CurveData = {id:"curve",layer:"source",kind:"Polyline",closed:false,points:[{x:0,y:0,z:0},{x:1,y:0,z:0}]};
  function fixture():CurrentLayerScope {
    const wall={...makeBox(2,4,3,{x:0,y:0,z:0}),layer:"source",id:"box"};
    return { target:"target", layers:[layer("target"),layer("source")],
      meshes:[wall,{...wall,id:"untouched"}], curves:[line],
      meshIds:["box"],curveIds:["curve"],
      blockedMeshes:new Set(), blockedCurves:new Set(), mixed:false };
  }
  describe("ChangeToCurrentLayer all-or-none stage",()=>{
    it("creates one complete patch, keeping identities, geometry, and unselected references",()=>{
      const s=fixture();
      const done=stageCurrentLayerMove(s);
      expect(done.ok).toBe(true);
      if (!done.ok || !done.patch) throw Error("expected both patches");
      expect(done.count).toBe(2);
      expect(done.patch.sceneMeshes?.[0]).toEqual({...s.meshes[0],layer:"target"});
      expect(done.patch.sceneMeshes?.[0].positions).toBe(s.meshes[0].positions);
      expect(done.patch.sceneMeshes?.[1]).toBe(s.meshes[1]);
      expect(done.patch.sceneCurves).toEqual([{...line,layer:"target"}]);
      expect(s.meshes[0].layer).toBe("source");
      expect(line.layer).toBe("source");
    });
    it("rejects stale, blocked, duplicated, mixed and hidden-target selections instead of moving a subset",()=>{
      const masked={...layer("target"),layerLocked:{meshIds:[],curveIds:[]}};
      for (const change of [
        {target:"missing"}, {mixed:true}, {layers:[masked,layer("source")]},
        {layers:[layer("target"),layer("target"),layer("source")]},
        {blockedCurves:new Set(["curve"])},{blockedMeshes:new Set(["box"])},
        {meshIds:["box","stale"]},{curveIds:["curve","curve"]},
        {curves:[line,{...line}]}, {meshes:[...fixture().meshes,{...fixture().meshes[0],id:"curve"}]},
      ]) expect(stageCurrentLayerMove({...fixture(),...change}).ok).toBe(false);
    });
    it("does not emit a patch on empty or already-on-layer selection",()=>{
      expect(stageCurrentLayerMove({...fixture(),meshIds:[],curveIds:[]}).ok).toBe(false);
      const s=fixture(); s.target="source";
      expect(stageCurrentLayerMove(s)).toEqual({ok:true,count:0});
    });
  });

  describe("ChangeLayer named destination", () => {
    it("resolves exact stored spelling and preserves quoted names and existing option aliases", () => {
      const layers = [layer("East Wing"),layer("B")];
      for (const key of ["Layer","LayerName","Name","Target","To","NewLayer"]) {
        expect(namedLayerTarget(key+' = "east wing"',layers)).toEqual({name:"East Wing",create:false});
      }
      expect(namedLayerTarget("b",layers)).toEqual({name:"B",create:false});
      expect(namedLayerTarget("'一层 外墙'",layers)).toEqual({name:"一层 外墙",create:true});
    });

    it("never guesses the default, splits unquoted names or chooses between ambiguous layers", () => {
      for (const raw of ["","Layer=","Layer=East Wing","Layer=B To=C","Wrong=B",'Layer="B','""',"Layer=' '"])
        expect(namedLayerTarget(raw,[])).toBeUndefined();
      expect(namedLayerTarget("B",[layer("B"),layer("b")])).toBeUndefined();
    });

    it("adds a destination and both objects in one patch only after the entire selection passes", () => {
      const s = {...fixture(),target:"new",newLayer:layer("new")};
      const plan = stageCurrentLayerMove(s);
      if (!plan.ok || !plan.patch) throw Error("expected a single combined patch");
      expect(plan.patch.layers).toEqual([...s.layers,s.newLayer]);
      expect(plan.patch.sceneMeshes?.[0].layer).toBe("new");
      expect(plan.patch.sceneCurves?.[0].layer).toBe("new");
      expect(plan.patch).not.toHaveProperty("activeLayer");
      for (const change of [
        {meshIds:[],curveIds:[]},{blockedCurves:new Set(["curve"])},{meshIds:["missing"]},
        {mixed:true},{layers:[...s.layers,layer("NEW")]},{newLayer:layer("other")},
        {layers:[layer("source"),{...layer("new"),layerLocked:{meshIds:[],curveIds:[]}}],newLayer:undefined},
      ]) expect(stageCurrentLayerMove({...s,...change}).ok).toBe(false);
      expect(s.layers.map(l=>l.name)).toEqual(["target","source"]);
    });
  });
});

it("allows read-only detail of the writable member without granting a partial mesh edit", () => {
  const [ordinary, blocked] = ["ordinary","blocked"].map((id,x) => ({
    ...makeBox(1,1,1,{x,y:0,z:0}),id,
  }));
  const selected = [ordinary.id, blocked.id];
  const meshes = [ordinary, blocked];
  const scope: MeshTargetScope = {
    session:{},revision:1,mixed:false,selectedMeshIds:selected,sceneMeshes:meshes,
    instances:[],groups:[],history:new Map(),blocked:new Set([blocked.id]),layers:[],previews:[],
  };
  expect(captureMeshTargets(scope)).toBeNull();
  expect(planPropertyScope("What", {
    meshes,curves:[],selectedMeshIds:selected,selectedCurveIds:[],
    blockedMeshIds:[blocked.id],blockedCurveIds:[],
  })).toMatchObject({kind:"measure",meshes:[ordinary],curves:[]});
});
