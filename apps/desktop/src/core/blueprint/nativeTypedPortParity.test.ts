import {describe, expect, it} from "vitest";
import {buildCatalog} from "./catalog";
import {pinsCompatibleForWire} from "../../components/BlueprintCanvas";
import {blueprintPinTypeLabel,blueprintPinHelp} from "./blueprintComponentHelp";
import {exactBlueprintPreviewRequestV2} from "./exactBlueprintPreviewV2";
import {sameExactBlueprintOutput} from "./exactBlueprintOutputPins";
import {prepareExactBlueprintBakeV2,resolveExactBlueprintBakeSelectionV2} from "./exactBlueprintBakeV2";
import type {PinType} from "../../types/blueprint";

const catalog=buildCatalog();
const spec=(kind:string)=>catalog.find(n=>n.kind===kind)!;
const ep=(nodeKind:string,pinId:string,pinType:string)=>({nodeKind,pinId,pinType:pinType as PinType});
const bodyPorts=(kind:string)=>spec(kind).outputs.filter(p=>["Brep","BrepList","Geometry"].includes(p.pin_type)).map(p=>p.id);
describe("native typed ports available in Web and Tauri",()=>{
  it("exposes the actual two independent Diagrid native groups and typed sink while preserving old aliases",()=>{
    expect(spec("panel.diagrid_brep").inputs.find(p=>p.id==="brep")).toMatchObject({pin_type:"Brep",default_value:null});
    expect(spec("panel.diagrid_brep").outputs.map(p=>[p.id,p.pin_type])).toEqual([["frames_brep","BrepList"],["glass_brep","BrepList"],["frames","Geometry"],["glass","Geometry"]]);
    expect(spec("output.nurbs_brep").inputs.find(p=>p.id==="brep")).toMatchObject({pin_type:"Brep",default_value:null});
    for(const kind of ["nurbs.loft","nurbs.sweep1","nurbs.sweep2","nurbs.sphere","nurbs.revolve","nurbs.planar_trimmed"]){
      expect(spec(kind).outputs.find(p=>p.id==="brep")).toMatchObject({pin_type:"Brep",default_value:null});
    }
  });
  it("wires the certified ordered Diagrid BrepList to a native Brep sink and native Brep to transform, but refuses arbitrary raw geometry",()=>{
    const sink=ep("output.nurbs_brep","brep","Brep");
    for(const p of ["frames_brep","glass_brep"]){
      expect(pinsCompatibleForWire(ep("panel.diagrid_brep",p,"BrepList"),sink)).toBe(true);
    }
    expect(pinsCompatibleForWire(ep("nurbs.revolve","brep","Brep"),ep("panel.diagrid_brep","brep","Brep"))).toBe(true);
    expect(pinsCompatibleForWire(ep("nurbs.loft","brep","Brep"),ep("transform.move","geometry","Geometry"))).toBe(true);
    expect(pinsCompatibleForWire(ep("nurbs.loft","geometry","Geometry"),sink)).toBe(true);
    expect(pinsCompatibleForWire(ep("unknown.mesh","geometry","Geometry"),sink)).toBe(false);
    expect(pinsCompatibleForWire(ep("unknown.group","items","BrepList"),sink)).toBe(false);
    expect(pinsCompatibleForWire(ep("panel.diagrid_brep","frames_brep","BrepList"),ep("transform.move","geometry","Geometry"))).toBe(true);
  });
  it("connects authored Diagrid frame and glazing lists to read-only Mass Properties without coercing other BrepLists",()=>{
    const quantities=ep("math.brep_mass_props","geometry","Geometry");
    for(const port of ["frames_brep","glass_brep"]){
      expect(pinsCompatibleForWire(ep("panel.diagrid_brep",port,"BrepList"),quantities)).toBe(true);
    }
    expect(pinsCompatibleForWire(ep("panel.diagrid_brep","other","BrepList"),quantities)).toBe(false);
    expect(pinsCompatibleForWire(ep("unknown.group","items","BrepList"),quantities)).toBe(false);
  });
  it("admits known typed native BRep operands for the same exact transform, array and unary edit paths as Geometry",()=>{
    const source=ep("nurbs.extrude","brep","Brep");
    for (const kind of ["transform.rotate_z","transform.rotate_axis","transform.scale","transform.scale_xyz","transform.mirror",
      "transform.linear_array","transform.polar_array","transform.rectangular_array","list.array_2d","list.copy_to_points",
      "solid.offset","solid.shell","solid.cap_holes"]) {
      const target=ep(kind,"geometry","Geometry");
      expect(pinsCompatibleForWire(source,target),kind).toBe(true);
      expect(pinsCompatibleForWire(ep("unknown.native","brep","Brep"),target),kind).toBe(false);
    }
  });
  it("preserves both native Diagrid member groups through matched normal consumers without blanket list coercion",()=>{
    for (const port of ["frames_brep","glass_brep"]){
      const typed=ep("panel.diagrid_brep",port,"BrepList");
      for (const kind of ["transform.move","transform.rotate_z","transform.rotate_axis","transform.scale","transform.scale_xyz",
        "transform.linear_array","transform.polar_array","transform.rectangular_array","list.array_2d","list.copy_to_points",
        "solid.offset","solid.shell","solid.cap_holes","brep.deconstruct_topology","solid.fillet_edges_exact",
        "solid.chamfer_edges_exact","solid.shell_openings_exact"]) {
        const target=ep(kind,"geometry","Geometry");
        expect(pinsCompatibleForWire(typed,target),kind).toBe(true);
        expect(pinsCompatibleForWire(ep("unknown.group","items","BrepList"),target),kind).toBe(false);
      }
      expect(pinsCompatibleForWire(typed,ep("transform.mirror","geometry","Geometry"))).toBe(false);
    }
  });
  it("renders type-specific, bilingual opaque native pin labels instead of inherited geometry labels",()=>{
    for(const t of ["BrepList","NurbsCurve","NurbsSurface"] as PinType[]){
      expect(blueprintPinTypeLabel(t,true)).toMatch(/\p{Script=Han}/u);
      expect(blueprintPinTypeLabel(t,false)).toBe(t);
    }
    expect(blueprintPinHelp(spec("panel.diagrid_brep").outputs.find(p=>p.id==="frames_brep")!,"zh-CN",false,"panel.diagrid_brep").title).toMatch(/\p{Script=Han}/u);
  });
  it("requests certified solid/surface output aliases only once, but never collapses independent Diagrid frame and glass groups",()=>{
    const kindList=["nurbs.loft","nurbs.sweep1","nurbs.sweep2","nurbs.sphere"];
    for(const kind of kindList){
      expect(sameExactBlueprintOutput(kind,"brep","geometry")).toBe(true);
      const g={nodes:[{id:"n",kind}],wires:[]};
      const p=exactBlueprintPreviewRequestV2(g,()=>["geometry","brep"],.001);
      expect(p.ok&&p.value.outputs).toHaveLength(1);
    }
    const g={nodes:[{id:"diagrid",kind:"panel.diagrid_brep"}],wires:[]};
    const p=exactBlueprintPreviewRequestV2(g,bodyPorts,.001);
    expect(p.ok&&p.value.outputs.map(x=>x.port)).toEqual(["frames_brep","glass_brep"]);
    expect(sameExactBlueprintOutput("panel.diagrid_brep","frames_brep","glass_brep")).toBe(false);
  });

  it("routes ordinary native Bake once for same-body aliases, and retains distinct physical Diagrid sinks",()=>{
    const graph={nodes:[{id:"sweep",kind:"nurbs.sweep1"},{id:"frames",kind:"output.nurbs_brep"},{id:"glass",kind:"output.nurbs_brep"},{id:"diagrid",kind:"panel.diagrid_brep"}],
      wires:[{from_node:"diagrid",from_pin:"frames_brep",to_node:"frames",to_pin:"brep"},{from_node:"diagrid",from_pin:"glass_brep",to_node:"glass",to_pin:"brep"}]};
    const evaluate=exactBlueprintPreviewRequestV2(graph,bodyPorts,.001);
    expect(evaluate.ok&&evaluate.value.outputs.map(p=>[p.node,p.port])).toEqual([["sweep","geometry"],["diagrid","frames_brep"],["diagrid","glass_brep"]]);
    const pins=[{node:"sweep",port:"geometry",status:"ready" as const},{node:"diagrid",port:"frames_brep",status:"ready" as const,memberCount:36},{node:"diagrid",port:"glass_brep",status:"ready" as const,memberCount:14}];
    const rendered={graph,evaluationRevision:1,complete:true,pins};
    const selected=resolveExactBlueprintBakeSelectionV2(graph,pins,["frames","glass"]);
    expect(selected).toEqual({kind:"pins",pins:[{node:"diagrid",port:"frames_brep"},{node:"diagrid",port:"glass_brep"}]});
    const all=prepareExactBlueprintBakeV2(rendered,rendered,{kind:"all"},{documentId:"doc",revision:0},(node,port,item)=>[node,port,item??"one"].join(":"));
    expect(all.kind==="ready"&&all.request.outputs).toHaveLength(51);
    if(all.kind!=="ready") throw Error("not ready");
    expect(all.request.outputs.filter(p=>p.node==="sweep")).toHaveLength(1);
    expect(all.request.outputs.filter(p=>p.port==="frames_brep")).toHaveLength(36);
    expect(all.request.outputs.filter(p=>p.port==="glass_brep")).toHaveLength(14);
  });

  it("connects native ordered circular holes to Planar Trimmed through the matched curve transformation route",()=>{
    const holes=ep("nurbs.planar_trimmed","holes","CurveList");
    expect(pinsCompatibleForWire(ep("list.collect_curves","curves","CurveList"),holes)).toBe(true);
    expect(pinsCompatibleForWire(ep("transform.move","geometry","Geometry"),holes)).toBe(true);
    expect(pinsCompatibleForWire(ep("transform.mirror","geometry","Geometry"),holes)).toBe(true);
    expect(pinsCompatibleForWire(ep("curve.circle_plane","curve","Curve"),holes)).toBe(true);
    expect(pinsCompatibleForWire(ep("solid.box","geometry","Geometry"),holes)).toBe(false);
  });
});

describe("native trim, thicken and split surface ports",()=>{
  it("preserves all old trim pin positions, declares explicit UV-space mode and accepts only known native surface inputs",()=>{
    const trim=spec("nurbs.trim_srf"),offset=spec("nurbs.offset_shell");
    expect(trim.inputs.map(p=>p.id)).toEqual(["surface","outer_curve","holes","thickness","u_samples","v_samples","uv_space"]);
    expect(trim.inputs[0].pin_type).toBe("Brep");expect(trim.inputs[6].default_value).toEqual({kind:"Bool",value:false});
    expect(offset.inputs[0].pin_type).toBe("Brep");
    for(const kind of [trim.kind,offset.kind])expect(spec(kind).outputs.map(p=>[p.id,p.pin_type])).toEqual([["brep","Brep"],["geometry","Geometry"]]);
    expect(pinsCompatibleForWire(ep("solid.plane","geometry","Geometry"),ep(trim.kind,"surface","Brep"))).toBe(true);
    expect(pinsCompatibleForWire(ep("nurbs.loft","brep","Brep"),ep(trim.kind,"surface","Brep"))).toBe(true);
    expect(pinsCompatibleForWire(ep(trim.kind,"geometry","Geometry"),ep(offset.kind,"brep","Brep"))).toBe(true);
    expect(pinsCompatibleForWire(ep("solid.revolve","geometry","Geometry"),ep(offset.kind,"brep","Brep"))).toBe(true);
    expect(pinsCompatibleForWire(ep("brep.extract_faces","geometry","Geometry"),ep(offset.kind,"brep","Brep"))).toBe(true);
    expect(pinsCompatibleForWire(ep("nurbs.revolve","geometry","Geometry"),ep(offset.kind,"brep","Brep"))).toBe(true);
    expect(pinsCompatibleForWire(ep("unknown.mesh","geometry","Geometry"),ep(trim.kind,"surface","Brep"))).toBe(false);
    expect(blueprintPinHelp(trim.inputs[6],"zh-CN",false,trim.kind).steps.join(" ")).toContain("X=u");
    expect(blueprintPinHelp(offset.inputs[1],"zh-CN",false,offset.kind).rows).toContainEqual({label:"单位",value:"米（m）"});
  });
  it("connects each actual named plane section result to native sinks and surface operands",()=>{
    for(const kind of ["solid.slice_plane","solid.brep_split_plane"]){
      expect(spec(kind).outputs.map(p=>[p.id,p.pin_type])).toEqual([["front","Geometry"],["back","Geometry"]]);
      for(const port of ["front","back"]){
        for(const [target,pin,type] of [["output.nurbs_brep","brep","Brep"],["output.viewport","geometry","Geometry"],["nurbs.trim_srf","surface","Brep"],["nurbs.offset_shell","brep","Brep"]]){
          expect(pinsCompatibleForWire(ep(kind,port,"Geometry"),ep(target,pin,type))).toBe(true);
        }
      }
      expect(pinsCompatibleForWire(ep(kind,"unknown","Geometry"),ep("output.nurbs_brep","brep","Brep"))).toBe(false);
    }
    expect(pinsCompatibleForWire(ep("unknown.mesh","front","Geometry"),ep("output.nurbs_brep","brep","Brep"))).toBe(false);
  });
  it("exposes four separate native mixed split outputs with usable native sinks, not a dropped or aliased group",()=>{
    const split=spec("nurbs.split_surfaces");
    expect(split.inputs.map(p=>[p.id,p.pin_type])).toEqual([["patch","Geometry"],["plane","Geometry"]]);
    expect(split.outputs.map(p=>[p.id,p.pin_type])).toEqual([["patch_low","Geometry"],["patch_high","Geometry"],["plane_low","Geometry"],["plane_high","Geometry"]]);
    expect(pinsCompatibleForWire(ep("nurbs.loft","brep","Brep"),ep(split.kind,"patch","Geometry"))).toBe(true);
    expect(pinsCompatibleForWire(ep("solid.plane","geometry","Geometry"),ep(split.kind,"plane","Geometry"))).toBe(true);
    for(const p of split.outputs){
      expect(pinsCompatibleForWire(ep(split.kind,p.id,"Geometry"),ep("output.nurbs_brep","brep","Brep"))).toBe(true);
      expect(pinsCompatibleForWire(ep(split.kind,p.id,"Geometry"),ep("transform.move","geometry","Geometry"))).toBe(true);
    }
  });

  it("wires either native plane split half directly to the facade input, not an arbitrary multi-output port", ()=>{
    const facade=ep("panel.diagrid_brep","brep","Brep");
    for(const kind of ["solid.slice_plane","solid.brep_split_plane"]){
      for(const port of ["front","back"])
        expect(pinsCompatibleForWire(ep(kind,port,"Geometry"),facade)).toBe(true);
    }
    expect(pinsCompatibleForWire(ep("unknown.mesh","front","Geometry"),facade)).toBe(false);
    // Front is a certified native body, not an arbitrary multi-output port.
    expect(pinsCompatibleForWire(ep("solid.slice_plane","front","Geometry"),ep("output.nurbs_brep","brep","Brep"))).toBe(true);
  });
});
