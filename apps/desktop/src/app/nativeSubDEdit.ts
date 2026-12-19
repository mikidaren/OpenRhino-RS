import type { SubDCage } from "../core/geometry/subd";
import type { ArchObjectProps, RhinoUnitSystem, SubDComponent, SubObjectSelection, TriMeshData } from "../types/blueprint";
import { findOptString } from "./sceneHelpers";

type Edit = "Stitch" | "Slide" | "CreaseSubDEdge" | "SubDCrease" | "Crease" | "RemoveCrease" | "InsertEdge" | "Bridge" | "DeleteFaces" | "Delete" | "Fill";
type ComponentPick = Pick<SubObjectSelection, "meshId" | "controlComponent">;
type Edge = [number, number];
type CreatedSubD = {
  cage: SubDCage;
  appearance: Pick<TriMeshData, "opacity" | "roughness" | "metalness">;
};
type EditResult =
  | { ok: false; message: string }
  | { ok: true; nextCages: Map<string, SubDCage>; touched: Set<string>; changed: number; created?: CreatedSubD; postSelection?: SubObjectSelection[] };

export function isNativeSubDEdit(name: string): name is Edit {
  return name === "Stitch" || name === "Slide" || isSoftCreaseEdit(name) || name === "Crease" || name === "RemoveCrease" || name === "InsertEdge" ||
    name === "Bridge" || name === "DeleteFaces" || name === "Delete" || name === "Fill";
}

/** A macro forces hasExplicitArgs even for bare Fill. Inspect actual input
 * so only explicit options bypass the ordinary mesh/curve fan fallback. */
export function hasNativeFillOptions(parsed:{rawArgs:string;options:Record<string,string>}):boolean {
  return !!parsed.rawArgs.trim() || Object.entries(parsed.options).some(([k,v]) =>
    k.toLowerCase() !== "mode" || v.toLowerCase() !== "singleface");
}

export function isSoftCreaseEdit(name: string): name is "CreaseSubDEdge" | "SubDCrease" {
  return name === "CreaseSubDEdge" || name === "SubDCrease";
}

/** Bare command remains blank until the user explicitly supplies a weight. */
export function softCreaseInput(options: Record<string,string>): string {
  const fields = Object.entries(options).filter(([k,v]) => !(k === "Weight" && v === ""));
  if (fields.length > 1 || fields.some(([key]) => !/^(weight|constantweight)$/i.test(key))) {
    throw Error("Only ConstantWeight is supported. Use Crease for a hard crease.");
  }
  return fields[0]?.[1].trim().replace(/%$/, "") ?? "";
}

export function softCreasePercent(input: string): number | null {
  if (!/^(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)$/.test(input)) return null;
  const value = Number(input);
  return value >= 0 && value <= 100 ? value : null;
}

// Partition by shared vertex, but preserve pick order within each chain:
// Bridge uses that order to determine the seam, not traversal order.
function bridgeChains(edges: Edge[]): [Edge[], Edge[]] {
  const incident = new Map<number, number[]>();
  edges.forEach((edge, i) => {
    for (const v of edge) {
      if (!incident.has(v)) incident.set(v, []);
      incident.get(v)!.push(i);
    }
  });
  const groups = new Map<number, number>();
  const chains: Edge[][] = [];
  for (let i = 0; i < edges.length; i++) {
    if (groups.has(i)) continue;
    const group = chains.length;
    chains.push([]);
    const stack = [i];
    while (stack.length) {
      const j = stack.pop()!;
      if (groups.has(j)) continue;
      groups.set(j, group);
      for (const v of edges[j]!) {
        for (const k of incident.get(v) ?? []) stack.push(k);
        incident.delete(v);
      }
    }
  }
  if (chains.length !== 2) throw Error("Select two disjoint naked chains, following each chain in order.");
  edges.forEach((edge, i) => chains[groups.get(i)!]!.push(edge));
  return [chains[0]!, chains[1]!];
}

/** Stage an atomic edit. Caller owns selection eligibility, prompts, history
 * and rendering. Invalid options return an informational message; rejected
 * geometry throws without publishing even a partial cage map. */
export async function stageNativeSubDEdit(
  name: Edit,
  options: Record<string, string>,
  entries: readonly ComponentPick[],
  cages: ReadonlyMap<string, SubDCage>,
  sceneMeshes?: readonly TriMeshData[],
  units: RhinoUnitSystem = "m",
  archProps?: Readonly<Record<string,ArchObjectProps>>,
): Promise<EditResult> {
  const option = (keys: string[], fallback: string) =>
    (findOptString(options, keys) ?? fallback).toLowerCase();
  const fillMode = name === "Fill" ? option(["Mode","FaceType"],"SingleFace").trim() : "";
  if (name === "Fill") {
    const keys = Object.keys(options);
    if (keys.length > 1 || keys.some(k => !/^(Mode|FaceType)$/i.test(k)) ||
        !["singleface","triangulated","trianglefan"].includes(fillMode)) {
      return { ok:false, message:"Fill: specify one mode: SingleFace, Triangulated or TriangleFan. Other modes are unavailable." };
    }
    if (!entries.length || (fillMode !== "singleface" && entries.some(e=>e.meshId!==entries[0]!.meshId))) {
      return { ok:false, message:"Fill: select one complete naked control loop on a single SubD." };
    }
  }
  if (name === "InsertEdge") {
    const { stageInsertRing } = await import("./stageInsertRing");
    return stageInsertRing(options,entries,cages,units);
  }
  const soft = isSoftCreaseEdit(name);
  const weight = soft ? softCreasePercent(softCreaseInput(options)) : null;
  if (soft && (weight === null || !entries.length)) {
    return { ok:false, message:"Select interior SubD edges and enter a weight from 0 to 100%." };
  }
  const deleting = name === "DeleteFaces" || name === "Delete";
  const grouped = new Map<string, SubDComponent[]>();
  for (const { meshId, controlComponent } of entries) {
    if (controlComponent?.kind !== (deleting ? "face" : "edge")) throw Error("Invalid SubD control selection.");
    if (!grouped.has(meshId)) grouped.set(meshId, []);
    grouped.get(meshId)!.push(controlComponent);
  }
  // A joined object retains a single architectural finish by object ID.
  const differentFinish=(a:string,b:string)=>
    (["materialId","customColor","customOpacity","customRoughness","customMetalness"] as const)
      .some(key=>archProps?.[a]?.[key]!==archProps?.[b]?.[key]);
  if (name === "Stitch") {
    const [a,b]=grouped.keys();
    const count=grouped.get(a)?.length;
    if (grouped.size!==2 || !count || count>4 || grouped.get(b)?.length!==count ||
        Object.keys(options).some(k=>k.toLowerCase()!=="location"))
      return {ok:false,message:"Stitch: select equal open chains (1–4 naked edges per SubD). Location=Average, First or Second."};
    if (differentFinish(a,b))
      return {ok:false,message:"Stitch: match architectural materials and custom overrides first."};
    const side=(meshId:string)=>{
      const cage=cages.get(meshId),mesh=sceneMeshes?.find(m=>m.id===meshId);
      if(!cage || (sceneMeshes&&!mesh)) throw Error("Missing SubD.");
      const [edge,...more]=grouped.get(meshId)!.flatMap(c=>c.kind==="edge"?[c.vertices]:[]);
      return {cage,edge,more,mesh};
    };
    const {stitchSubDPair}=await import("../core/geometry/subdStitchPair");
    const cage=stitchSubDPair(side(a),side(b),option(["Location"],"average"));
    const nextCages=new Map(cages);
    nextCages.set(a,cage);
    nextCages.delete(b);
    return {ok:true,nextCages,touched:new Set(grouped.keys()),changed:count+1};
  }
  if (name === "Slide" && grouped.size !== 1) {
    return {ok:false,message:"Slide: select a single SubD control edge or loop on one cage."};
  }
  if (name === "Bridge") {
    const joinValue = option(["Join"], "Yes");
    const join = ["yes", "true", "1"].includes(joinValue);
    if (!join && !["no", "false", "0"].includes(joinValue))
      return { ok:false, message:"Bridge: use Join=Yes or Join=No." };
    if (!join && (grouped.size !== 2 || findOptString(options, ["Crease"]) !== undefined))
      return { ok:false, message:"Bridge: Join=No needs two distinct SubDs. Omit Crease for a stand-alone bridge." };
    const count = option(["Segments"], "1");
    const segments = Number(count);
    const straight = findOptString(options, ["Straightness"]);
    if (!/^[1-9]\d*(?:\.0+)?$/.test(count) || !Number.isSafeInteger(segments))
      return { ok:false, message:"Bridge: Segments must be a positive integer." };
    if (segments > 1 || straight !== undefined) {
      if (grouped.size !== 2 || !/^100(?:\.0+)?%?$/.test(straight ?? ""))
        return { ok:false, message:"Bridge: for multiple segments select two distinct SubDs and set Straightness=100. Curved transitions are not supported." };
    }
    const crease = option(["Crease"], "");
    if (grouped.size < 1 || grouped.size > 2 ||
        Object.keys(options).some(k => !/^(segments|join|crease|straightness)$/i.test(k)) ||
        (findOptString(options, ["Crease"]) !== undefined &&
          (grouped.size !== 2 || !["yes","true","1","no","false","0"].includes(crease)))) {
      return { ok:false, message:"Bridge: select two equal naked chains on one or two SubDs. Crease requires Join=Yes between objects." };
    }
    if (grouped.size === 2) {
      const [firstId, secondId] = [...grouped.keys()];
      const firstMesh = sceneMeshes?.find(m => m.id === firstId);
      const secondMesh = sceneMeshes?.find(m => m.id === secondId);
      if (sceneMeshes && (!firstMesh || !secondMesh))
        return { ok:false, message:"Bridge: an input object is no longer in the scene." };
      if (join && differentFinish(firstId,secondId))
        return {ok:false,message:"Bridge: match architectural materials and custom overrides first or use Join=No."};
      if (join && firstMesh && secondMesh) {
        if (firstMesh.layer !== secondMesh.layer ||
            firstMesh.color.some((value, i) => value !== secondMesh.color[i]) ||
            (["opacity", "roughness", "metalness"] as const).some(key => firstMesh[key] !== secondMesh[key]) ||
            firstMesh.vertexColors?.length || secondMesh.vertexColors?.length || firstMesh.heatmapMeta || secondMesh.heatmapMeta) {
          return { ok:false, message:"Bridge: the joined cages must have matching object materials and layers." };
        }
      }
      // Map insertion order is pick order, not scene order. Never partition
      // different cages by bare vertex ID: their local numbers may coincide.
      const [first,second] = [...grouped].map(([id, components]) => {
        const cage = cages.get(id);
        if (!cage) throw Error("The selected SubD no longer exists.");
        return { id, cage, edges: components.flatMap(c => c.kind === "edge" ? [c.vertices] : []) };
      });
      const { bridgeSubDCages } = await import("../core/geometry/subdBridgeCages");
      const result = bridgeSubDCages(first,second,{
        segments, join, straightness:straight === undefined ? undefined : 100,
        crease:crease ? ["yes","true","1"].includes(crease) : undefined,
      });
      if (result.replaceId === null) {
        // Copy only object-level appearance, never vertex arrays from another topology.
        const { opacity, roughness, metalness } = firstMesh ?? {};
        if (firstMesh) {
          result.cage.layer = firstMesh.layer;
          result.cage.color = [...firstMesh.color];
        }
        return { ok:true, nextCages:new Map(cages), touched:new Set(), changed:result.faceIds.length,
          created:{ cage:result.cage, appearance:{ opacity, roughness, metalness } } };
      }
      const nextCages = new Map(cages);
      nextCages.set(result.replaceId, result.cage);
      for (const id of result.removeIds) nextCages.delete(id);
      return { ok:true, nextCages, touched:new Set(grouped.keys()), changed:result.faceIds.length };
    }
  }

  const nextCages = new Map(cages);
  let changed = 0;
  for (const [id, picked] of grouped) {
    const cage = cages.get(id);
    if (!cage) throw Error("The selected SubD no longer exists.");
    if (deleting) {
      const { deleteSubDFaces } = await import("../core/geometry/subdDeleteFaces");
      const faces = picked.flatMap(c => c.kind === "face" ? [c.index] : []);
      const result = deleteSubDFaces(cage, faces);
      if (result.cage.faces.length) nextCages.set(id, result.cage);
      else nextCages.delete(id);
      changed += faces.length;
      continue;
    }
    const edges = picked.flatMap(c => c.kind === "edge" ? [c.vertices] : []);
    if (name === "Slide") {
      const { slideAcross } = await import("../core/geometry/subdSlide");
      const result = slideAcross(cage, edges, options, units);
      if (!result.ok) return result;
      nextCages.set(id,result.cage);
      changed += result.changed;
    } else if (soft && weight !== null) {
      const { setSubDSoftCrease } = await import("../core/geometry/subdSoftCreaseEdit");
      const result = setSubDSoftCrease(cage, edges, weight);
      if (!result.ok) throw Error(result.error);
      nextCages.set(id,result.cage);
      changed += result.changed;
    } else if (name === "Bridge") {
      const { bridgeSubDChains } = await import("../core/geometry/subdBridge");
      const [first, second] = bridgeChains(edges);
      const result = bridgeSubDChains(cage, first, second, { segments: 1, join: true });
      nextCages.set(id, result.cage);
      changed += result.faceIds.length;
    } else if (name === "Fill") {
      const result = fillMode === "trianglefan"
        ? (await import("../core/geometry/subdFillTriangleFan")).fillSubDTriangleFan(cage,edges)
        : fillMode === "triangulated"
        ? (await import("../core/geometry/subdFillTriangulated")).fillSubDTriangulated(cage,edges)
        : (await import("../core/geometry/subdFill")).fillSubDBoundary(cage,edges);
      if (!result.ok) throw Error(result.error);
      nextCages.set(id, result.cage);
      changed += "faceIds" in result ? result.faceIds.length : 1;
    } else {
      const { setSubDControlEdgeCrease } = await import("../core/geometry/subd");
      const result = setSubDControlEdgeCrease(cage, edges, name === "Crease");
      if (!result.ok) throw Error(result.error);
      nextCages.set(id, result.cage);
      changed += result.changed;
    }
  }
  return { ok: true, nextCages, touched: new Set(grouped.keys()), changed };
}
