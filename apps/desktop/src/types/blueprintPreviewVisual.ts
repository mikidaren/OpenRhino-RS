/** Stateless Rust preview only. Never a selectable or authorship CAD entity. */
export type PreviewXYZ = Readonly<{x:number;y:number;z:number}>;
export type PreviewTuple = readonly [number,number,number];
export type BlueprintPreviewPayload =
  | Readonly<{kind:"points";points:readonly PreviewXYZ[]}>
  | Readonly<{kind:"curve";origin:PreviewXYZ;positions:readonly PreviewTuple[]}>
  | Readonly<{kind:"vectors";arrows:readonly Readonly<{base:PreviewXYZ;vector:PreviewXYZ}>[]}>;
export type BlueprintPreviewVisual = BlueprintPreviewPayload & Readonly<{
  id:string;node:string;port:string;accent?:boolean;
}>;
