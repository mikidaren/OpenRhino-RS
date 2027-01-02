import type {NodeSpec,PinDef,PinType} from "../../types/blueprint";

/** Ports below are native-catalogue contracts for the certified editable
 * modeling chain, not display mesh conversions. Raw NurbsCurve/NurbsSurface
 * carriers remain typed-only compatibility data until exact consuming routes
 * exist; the Curve or Brep alias is the currently certified visual output. */
const output=(id:string,name:string,pin_type:PinType):PinDef=>({id,name,pin_type,direction:"Output",default_value:null});
const bodyAliases = new Set(["nurbs.cylinder","nurbs.sphere","nurbs.torus","nurbs.revolve","nurbs.loft","nurbs.sweep1","nurbs.sweep2","nurbs.extrude","nurbs.planar_trimmed","nurbs.trim_srf","nurbs.offset_shell"]);
export const certifiedNativeBrepAliasKind=(kind:string|undefined|null):boolean=>kind!=null&&bodyAliases.has(kind);

export function applyNativeTypedPorts(specs:NodeSpec[]):NodeSpec[]{
  return specs.map(spec=>{
    if(certifiedNativeBrepAliasKind(spec.kind)){
      const brep=output("brep","Brep","Brep");
      // Actual native body aliases are shown in native order, with the
      // existing Geometry port intact for previously authored graphs.
      const outputs=spec.outputs.filter(p=>p.id!=="brep");
      return {...spec,outputs:spec.kind==="nurbs.planar_trimmed"||spec.kind==="nurbs.sweep2"||spec.kind==="nurbs.trim_srf"||spec.kind==="nurbs.offset_shell"?[brep,...outputs]:[...outputs,brep]};
    }
    if(spec.kind==="panel.diagrid_brep"){
      return {...spec,inputs:spec.inputs.map(p=>p.id==="brep"?{...p,pin_type:"Brep",default_value:null}:p),
        outputs:[output("frames_brep","Frames Brep","BrepList"),output("glass_brep","Glass Brep","BrepList"),...spec.outputs.filter(p=>p.id!=="frames_brep"&&p.id!=="glass_brep")]};
    }
    if(spec.kind==="output.nurbs_brep"){
      return {...spec,inputs:spec.inputs.map(p=>p.id==="brep"?{...p,pin_type:"Brep",default_value:null}:p)};
    }
    return spec;
  });
}

/** The port types alone do not establish that a Geometry value is native.
 * Permit only explicitly implemented body routes; never blanket cast Mesh. */
const bodyGeometryKinds=new Set([
  "solid.box","solid.cylinder","solid.cone","solid.sphere","solid.ellipsoid","solid.torus","solid.tube",
  "solid.tcone","solid.pyramid","solid.truncated_pyramid","solid.paraboloid","solid.beam",
  "solid.extrude","solid.pipe","solid.sweep_rect","solid.loft_sections","solid.loft_tower","solid.plane",
  "solid.cap_holes","solid.boolean_union","solid.boolean_difference","solid.boolean_intersection","solid.boolean_split",
  "solid.fillet_edges_exact","solid.chamfer_edges_exact","solid.shell_openings_exact","solid.boolean_many","solid.boolean_sets","solid.join_sheets",
  "transform.move","transform.rotate_z","transform.rotate_axis","transform.scale","transform.scale_xyz","transform.mirror",
  "transform.linear_array","transform.rectangular_array","transform.polar_array","list.array_2d",
  "list.beams_between","brep.extract_faces"
]);
// Mirror the native geometry_input_source routes: ordered matched bodies
// preserve all members; scalar Mirror remains a single-body operation.
const matchedNativeBodyKinds=new Set(["transform.move","transform.rotate_z","transform.rotate_axis","transform.scale","transform.scale_xyz",
  "transform.linear_array","transform.rectangular_array","transform.polar_array","list.array_2d","list.copy_to_points",
  "solid.offset","solid.shell","solid.cap_holes","brep.deconstruct_topology","solid.fillet_edges_exact",
  "solid.chamfer_edges_exact","solid.shell_openings_exact","math.brep_mass_props","solid.join_sheets"]);
type Endpoint=Readonly<{nodeKind?:string|null;pinId:string;pinType:PinType}>;
const diagrid=(e:Endpoint)=>e.nodeKind==="panel.diagrid_brep"&&["frames_brep","glass_brep"].includes(e.pinId);
const nativePlaneSectionOutput=(e:Endpoint)=>e.pinType==="Geometry"&&["solid.slice_plane","solid.brep_split_plane"].includes(e.nodeKind??"")&&["front","back"].includes(e.pinId);
const nativeBrepSink=(e:Endpoint)=>e.pinType==="Brep"&&e.pinId==="brep"&&(e.nodeKind==="output.nurbs_brep"||e.nodeKind==="panel.diagrid_brep");

export function nativeTypedPortsCompatible(input:Endpoint,source:Endpoint):boolean {
  // Native grouped BRep output can feed the native BRep output component;
  // it is not a loose list coercion into arbitrary Geometry or a second panel.
  if(input.nodeKind==="output.nurbs_brep"&&nativeBrepSink(input)&&source.pinType==="BrepList"&&diagrid(source))return true;
  const booleanInput=input.nodeKind==="solid.boolean_many"&&input.pinId==="geometry"||
    input.nodeKind==="solid.boolean_sets"&&["a","b"].includes(input.pinId);
  const collectorInput=input.nodeKind==="list.collect_geometry"&&["list_a","g0","g1","g2","g3","g4","g5","g6","g7"].includes(input.pinId);
  const joinInput=input.nodeKind==="solid.join_sheets"&&input.pinId==="geometry";
  if(booleanInput||collectorInput||joinInput){
    if(source.pinType==="GeometryList"&&source.pinId==="list"&&["list.array_2d","list.collect_geometry"].includes(source.nodeKind??""))return true;
    if(source.pinType==="Geometry"&&input.pinType==="GeometryList")return true;
    if(source.pinType==="Brep"&&source.pinId==="brep"&&certifiedNativeBrepAliasKind(source.nodeKind))return true;
    if(source.pinType==="BrepList"&&diagrid(source))return true;
  }
  const matchedBodyInput=input.pinType==="Geometry"&&input.pinId==="geometry"&&matchedNativeBodyKinds.has(input.nodeKind??"");
  if(source.nodeKind==="list.collect_geometry"&&source.pinType==="GeometryList"&&source.pinId==="list"&&
    (matchedBodyInput||input.nodeKind==="output.viewport"&&input.pinId==="geometry"||
      input.nodeKind==="output.nurbs_brep"&&nativeBrepSink(input)))return true;
  // Only the same two authored Diagrid native lists may use these matched
  // Geometry sockets. A raw curve, mesh or unknown BrepList is not coerced.
  if(matchedBodyInput&&source.pinType==="BrepList"&&diagrid(source))return true;
  if((matchedBodyInput||(input.pinType==="Geometry"&&input.pinId==="geometry"&&input.nodeKind==="transform.mirror"))&&
      source.pinType==="Brep"&&source.pinId==="brep"&&certifiedNativeBrepAliasKind(source.nodeKind))return true;
  const surfaceInput=input.pinType==="Brep"&&((input.nodeKind==="nurbs.trim_srf"&&input.pinId==="surface")||(input.nodeKind==="nurbs.offset_shell"&&input.pinId==="brep"));
  if(surfaceInput&&source.pinType==="Geometry"){
    if(input.nodeKind==="nurbs.offset_shell"&&["solid.revolve","brep.extract_faces"].includes(source.nodeKind??"")&&source.pinId==="geometry")return true;
    if(source.nodeKind==="nurbs.split_surfaces"&&["patch_low","patch_high","plane_low","plane_high"].includes(source.pinId))return true;
    if(nativePlaneSectionOutput(source))return true;
    if(source.pinId==="geometry"&&(certifiedNativeBrepAliasKind(source.nodeKind)||["solid.plane","solid.extrude","solid.loft_sections","transform.move","transform.rotate_z","transform.rotate_axis","transform.scale","transform.scale_xyz","transform.mirror"].includes(source.nodeKind??"")))return true;
  }
  if(input.nodeKind==="nurbs.split_surfaces"&&input.pinType==="Geometry"&&["patch","plane"].includes(input.pinId)&&source.pinType==="Brep"&&source.pinId==="brep"&&certifiedNativeBrepAliasKind(source.nodeKind))return true;
  if(input.nodeKind==="panel.diagrid_brep"&&nativeBrepSink(input)&&source.pinType==="GeometryList"&&source.pinId==="list"&&["list.array_2d","list.collect_geometry"].includes(source.nodeKind??""))return true;
  // Legacy geometry aliases still work for exact sink and Diagrid source
  // routes. The kernel separately validates each wired lineage.
  if(nativeBrepSink(input)&&source.pinType==="Geometry"){
    if(nativePlaneSectionOutput(source))return true;
    if(input.nodeKind==="output.nurbs_brep"&&source.nodeKind==="nurbs.split_surfaces"&&["patch_low","patch_high","plane_low","plane_high"].includes(source.pinId))return true;
    if(source.nodeKind==="panel.diagrid_brep"&&input.nodeKind==="output.nurbs_brep"&&["frames","glass"].includes(source.pinId))return true;
    if(source.pinId==="geometry"&&(certifiedNativeBrepAliasKind(source.nodeKind)||bodyGeometryKinds.has(source.nodeKind??"")))return true;
  }
  return false;
}
