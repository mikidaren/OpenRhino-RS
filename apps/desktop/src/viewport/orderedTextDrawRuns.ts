// Proof/planning only. No renderer, materials, scene objects or hit targets
// are created here. Actual texture/fragment equivalence is a caller receipt.

export const ordinaryDraftingTextMaterial = Object.freeze({
  visible:true, transparent:true, depthTest:false, depthWrite:true,
  opacity:1, normalBlend:true, premultipliedAlpha:false, alphaTest:0,
  toneMapped:true, fog:true, defaultBillboard:true, whiteTint:true,
  colorWrite:true, stencilWrite:false, clipping:false, alphaHash:false,
  alphaToCoverage:false, exactSourceSampler:true,
});

export type DraftingTextMaterial = {
  readonly [K in keyof typeof ordinaryDraftingTextMaterial]:
    (typeof ordinaryDraftingTextMaterial)[K] extends boolean ? boolean : number;
};
export type DraftingTextDrawStamp = Readonly<{
  /** Three source Sprite ID; not a newly created atlas mesh/instance ID. */
  id: number;
  groupOrder: number;
  renderOrder: number;
  /** Renderer clip-space Z evaluated at the source Sprite's world position. */
  clipZ: number;
  /** Source texture identity, and verified sampler/atlas page binding. */
  texture: string;
  binding: string;
  material: DraftingTextMaterial;
}>;
export type TextDrawRun = Readonly<{
  groupOrder:number;
  renderOrder:number;
  binding:string;
  spriteIds:readonly number[];
}>;
export type OrderedTextPlan =
  | { kind:"batch"; runs:readonly TextDrawRun[] }
  | { kind:"native"; reason:"scene-order"|"invalid"|"material"|"budget" };

const materialKeys = Object.keys(ordinaryDraftingTextMaterial) as (keyof DraftingTextMaterial)[];

/** Native Three 0.170 reversePainterSortStable for transparent sprites. */
export function compareTransparentText(a: DraftingTextDrawStamp, b: DraftingTextDrawStamp): number {
  return a.groupOrder - b.groupOrder || a.renderOrder - b.renderOrder || b.clipZ - a.clipZ || a.id - b.id;
}

/** Split an exactly known transparent range at state boundaries, never by
 * collecting noncontiguous matching textures. The caller must prove that no
 * native transparent object interleaves with this range for this camera.
 * Nothing in this planner substitutes for the renderer's Sprite culling or
 * exact texture-packing/shader proof. */
export function planOrderedTextDrawRuns(
  stamps: readonly DraftingTextDrawStamp[],
  options: Readonly<{ isolatedTransparentRange:boolean; maxSprites?:number; maxRuns?:number }>,
): OrderedTextPlan {
  if (!options.isolatedTransparentRange) return {kind:"native",reason:"scene-order"};
  const maxSprites=options.maxSprites??8192, maxRuns=options.maxRuns??128;
  if (!Number.isSafeInteger(maxSprites) || !Number.isSafeInteger(maxRuns) || maxRuns<1 ||
      maxSprites<1 || stamps.length>maxSprites) return {kind:"native",reason:"budget"};
  const ids=new Set<number>();
  const bindingByTexture=new Map<string,string>();
  for (const entry of stamps) {
    if (!Number.isSafeInteger(entry.id) || entry.id<0 || ids.has(entry.id) ||
        !Number.isFinite(entry.clipZ) || !Number.isFinite(entry.groupOrder) || !Number.isFinite(entry.renderOrder) ||
        !entry.texture || !entry.binding) return {kind:"native",reason:"invalid"};
    if (!entry.material || materialKeys.some(key=>entry.material[key]!==ordinaryDraftingTextMaterial[key]))
      return {kind:"native",reason:"material"};
    const binding=bindingByTexture.get(entry.texture);
    if (binding!==undefined && binding!==entry.binding) return {kind:"native",reason:"invalid"};
    bindingByTexture.set(entry.texture,entry.binding);
    ids.add(entry.id);
  }
  const sorted=[...stamps].sort(compareTransparentText);
  const runs:{groupOrder:number;renderOrder:number;binding:string;spriteIds:number[]}[]=[];
  for (const {id,groupOrder,renderOrder,binding} of sorted) {
    const previous=runs[runs.length-1];
    if (previous && previous.groupOrder===groupOrder && previous.renderOrder===renderOrder &&
        previous.binding===binding) previous.spriteIds.push(id);
    else {
      if (runs.length===maxRuns) return {kind:"native",reason:"budget"};
      runs.push({groupOrder,renderOrder,binding,spriteIds:[id]});
    }
  }
  return {kind:"batch",runs};
}
