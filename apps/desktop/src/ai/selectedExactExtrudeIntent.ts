/** Source-selection contract used by the panel independently of a geometry owner. */
export type CanonicalExtrusionInput=Readonly<{
  profileId:string;
  secondProfileId?:string;
  height:number;
}>;
import type { CurveData } from "../types/blueprint";

/** Research adapter; never solves, calls a provider, or authorizes geometry.
 * The shared kernel must resolve profileId against the current scene and
 * validate the actual ring/topology. */
type Clarification = "explicit-signed-world-z-metres" | "one-selected-contour" | "eligible-closed-contour" | "live-document";
type Clarify = Readonly<{kind:"clarify";reason:Clarification}>;

const signed="([+-](?:\\d+(?:\\.\\d*)?|\\.\\d+)(?:e[+-]?\\d+)?)";
const englishStart="^(?:please )?extrude the selected closed (?:profile|contour|polyline)";
const dialects=[
  new RegExp(englishStart+" by "+signed+" (?:m|metres?|meters?) along world z$","i"),
  new RegExp(englishStart+" along world z by "+signed+" (?:m|metres?|meters?)$","i"),
  new RegExp("^(?:请\\s*)?(?:把|将)\\s*(?:所选|选中的|已选)\\s*闭合(?:轮廓|折线)\\s*沿\\s*世界\\s*z\\s*轴\\s*挤出\\s*"+signed+"\\s*(?:m|米)$","i"),
];

export function readSelectedExtrudeIntent(prompt:string):
  Readonly<{kind:"literal";heightMetres:number}> | Clarify | Readonly<{kind:"not-extrude"}> {
  const text=prompt.normalize("NFKC").replace(/−/g,"-").trim()
    .replace(/[。.!！]+$/u,"").trim().replace(/\s+/g," ");
  const family=/^(?:please )?extrude(?:\s|$)/i.test(text)||
    /^(?:请\s*)?(?:挤出|(?:把|将|沿)[^。；!]{0,40}挤出)/u.test(text);
  if(!family) return {kind:"not-extrude"};
  for(const pattern of dialects){
    const match=pattern.exec(text);
    if(!match) continue;
    const heightMetres=Number(match[1]);
    if(Number.isFinite(heightMetres) && heightMetres!==0) return {kind:"literal",heightMetres};
  }
  return {kind:"clarify",reason:"explicit-signed-world-z-metres"};
}

type Contour = Readonly<{
  source:CurveData;
  /** The trusted App resolves ownership, layer visibility and locks. */
  standalone:boolean;
  writable:boolean;
}>;

/** ownerIds is the COMPLETE current selection, including non-curves and
 * subobject owners, not an inferred or filtered selection. */
export type ExtrudeSelection=Readonly<{
  session:object;
  revision:number;
  ownerIds:readonly string[];
  contour:Contour|null;
}>;

type BoundExtrude = Readonly<{
  kind:"bound";
  session:object;
  revision:number;
  source:CurveData;
  request:CanonicalExtrusionInput;
}>;

function eligibility(s:ExtrudeSelection):Clarification|null {
  if(!Number.isSafeInteger(s.revision)||s.revision<0) return "live-document";
  const contour=s.contour, source=contour?.source;
  const [id]=s.ownerIds;
  if(s.ownerIds.length!==1 || !id?.trim() || id.trim()!==id || (source && source.id!==id))
    return "one-selected-contour";
  if(!contour || !source || !source.closed || !contour.standalone || !contour.writable ||
    source.bakeSource || !["Polyline","Rectangle","Polygon"].includes(source.kind) ||
    source.points.length<3 || source.points.length>129)
    return "eligible-closed-contour";
  const first=source.points[0]!,last=source.points[source.points.length-1]!;
  const authored=source.points.length - (first.x===last.x && first.y===last.y && first.z===last.z ? 1 : 0);
  if(authored<3 || authored>128 || !source.points.every(p=>[p.x,p.y,p.z].every(Number.isFinite)&&p.z===first.z))
    return "eligible-closed-contour";
  return null;
}

export function bindSelectedExtrude(prompt:string,s:ExtrudeSelection):
  BoundExtrude|Clarify|Readonly<{kind:"not-extrude"}> {
  const intent=readSelectedExtrudeIntent(prompt);
  if(intent.kind!=="literal") return intent;
  const reason=eligibility(s);
  if(reason||!s.contour)return {kind:"clarify",reason:reason??"eligible-closed-contour"};
  return Object.freeze({kind:"bound",session:s.session,revision:s.revision,source:s.contour.source,
    request:Object.freeze({profileId:s.ownerIds[0]!,height:intent.heightMetres})});
}

export function stillCurrent(offer:BoundExtrude,live:ExtrudeSelection):boolean {
  return live.session===offer.session && live.revision===offer.revision && eligibility(live)===null &&
    live.contour?.source.id===offer.request.profileId && live.contour.source===offer.source;
}
