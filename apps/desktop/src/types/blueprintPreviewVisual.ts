/** Stateless Rust preview only. Never a selectable or authorship CAD entity. */
export type PreviewXYZ = Readonly<{x:number;y:number;z:number}>;
export type PreviewTuple = readonly [number,number,number];
export type BlueprintTopologyKind = "edge" | "face" | "vertex";
export type BlueprintTopologyItem = Readonly<{
  topologyId:string;positions:readonly PreviewTuple[];indices:readonly number[];
}>;
export type BlueprintTopologyMember = Readonly<{
  sourceNode:string;sourcePort:string;item:number;origin:PreviewXYZ;items:readonly BlueprintTopologyItem[];
}>;
export type BlueprintTopologyVisual = Readonly<{
  kind:"topology";topologyKind:BlueprintTopologyKind;members:readonly BlueprintTopologyMember[];
}>;
export type BlueprintCurvePreview = Readonly<{origin:PreviewXYZ;positions:readonly PreviewTuple[]}>;
export type BlueprintPreviewPayload =
  | Readonly<{kind:"points";points:readonly PreviewXYZ[]}>
  | (Readonly<{kind:"curve"}> & BlueprintCurvePreview)
  | Readonly<{kind:"curves";curves:readonly BlueprintCurvePreview[]}>
  | Readonly<{kind:"vectors";arrows:readonly Readonly<{base:PreviewXYZ;vector:PreviewXYZ}>[]}>
  | Readonly<{kind:"mesh";points:readonly PreviewXYZ[];triangles:readonly number[];edges:readonly number[]}>
  | BlueprintTopologyVisual;
export type BlueprintPreviewVisual = BlueprintPreviewPayload & Readonly<{
  id:string;node:string;port:string;accent?:boolean;
}>;
