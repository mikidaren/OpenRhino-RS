import type {ExactEditAuthorityV2,ExactEditSelectionV2} from "./exactEditV2";
import type {OrderedBooleanCommandV2} from "./orderedBooleanV2";

type Range = {min:number;max:number};
type Operation = "union"|"intersection"|"difference";
type Wire =
  | OrderedBooleanCommandV2
  | {type:"split_solid";body:string;cutter:string;inside_body:string}
  | {type:"cut_opening";body:string;outer_face:string;inner_face:string;angle_range:Range;sweep_range:Range};
type Reason = "staleSelection"|"bodyPairRequired"|"facePairRequired"|"unknownBody"|"unknownFace"|
  "invalidParameters"|"invalidOutputId";
type Resolution =
  | {kind:"ready";documentId:string;expectedRevision:number;command:Wire}
  | {kind:"rejected";reason:Reason}
  | {kind:"unhandled"};

const operations = new Map<string,Operation>([
  ["BooleanUnion","union"],["BooleanDifference","difference"],["BooleanIntersection","intersection"],
]);
const id=(v:string)=>typeof v==="string"&&v.trim().length>0&&!/[\x00-\x1f\x7f-\x9f]/.test(v);
const reject=(reason:Reason):Resolution=>({kind:"rejected",reason});
const numberToken="[+-]?(?:\\d+\\.?\\d*|\\.\\d+)(?:e[+-]?\\d+)?";
const pair="("+numberToken+")\\s*,\\s*("+numberToken+")";
const opening=new RegExp("^(Angle|Sweep)\\s*=\\s*"+pair+"\\s+(Angle|Sweep)\\s*=\\s*"+pair+"$","i");

function openingRanges(raw:string){
  if(raw.length>256)return;
  const m=opening.exec(raw.trim());
  if(!m)return;
  const first=m[1]!.toLowerCase(),second=m[4]!.toLowerCase();
  if(first===second)return;
  const [a,b,c,d]=[m[2],m[3],m[5],m[6]].map(Number) as [number,number,number,number];
  if(![a,b,c,d].every(Number.isFinite)||a>=b||c>=d)return;
  const A={min:a,max:b},B={min:c,max:d};
  const [angle_range,sweep_range]=first==="angle"?[A,B]:[B,A];
  if(sweep_range.min<0||sweep_range.max>1)return;
  return {angle_range,sweep_range};
}

/** Operands are ordered, mint-validated viewport picks supplied by the caller.
 * CutOpening uses the outer face chart (radians and normalized sweep height).
 * The session, not this parser, determines geometry and retired-ID validity. */
export function prepareExactBooleanV2(
  name:string,raw:string,selection:ExactEditSelectionV2|undefined,
  authority:ExactEditAuthorityV2|undefined,mintId:()=>string,
):Resolution{
  const operation=operations.get(name),cut=name==="CutOpening";
  const split=name==="BooleanSplit", ordinarySplit=name==="Split"&&raw.trim()===""&&selection?.targets.length===2;
  if(!operation&&!cut&&!split&&!ordinarySplit)return {kind:"unhandled"};
  if(!selection||!authority||!id(authority.documentId)||!Number.isSafeInteger(authority.revision)||
    authority.revision<0||authority.documentId!==selection.documentId||
    authority.revision!==selection.revision)return reject("staleSelection");
  const {documentId,revision,entities}=authority;
  const ready=(command:Wire):Resolution=>({kind:"ready",documentId,expectedRevision:revision,command});
  if(cut){
    const [left,right]=selection.targets;
    if(selection.targets.length!==2||!left||!right)return reject("facePairRequired");
    if(left.kind!=="face"||right.kind!=="face"||left.bodyId!==right.bodyId||left.faceId===right.faceId)
      return reject("facePairRequired");
    const body=left.bodyId,stored=entities.get(body);
    if(!id(body)||stored?.kind!=="body")return reject("unknownBody");
    if(!id(left.faceId)||!id(right.faceId)||!stored.faceIds.has(left.faceId)||!stored.faceIds.has(right.faceId))
      return reject("unknownFace");
    const ranges=openingRanges(raw);
    if(!ranges)return reject("invalidParameters");
    return ready({type:"cut_opening",body,outer_face:left.faceId,inner_face:right.faceId,...ranges});
  }
  if(raw.trim()!=="")return reject("invalidParameters");
  const targets=selection.targets;
  if(targets.length<2||targets.some(t=>t.kind!=="body"))return reject("bodyPairRequired");
  const operands=targets.flatMap(t=>t.kind==="body"?[t.bodyId]:[]);
  if(new Set(operands).size!==operands.length)return reject("bodyPairRequired");
  if(operands.some(body=>!id(body)||entities.get(body)?.kind!=="body"))return reject("unknownBody");
  if(operation==="union")return ready({type:"boolean_many",operation,operands});
  const [a,b]=operands as [string,string,...string[]];
  if(operation||split)return ready({type:"boolean_sets",operation:operation??"split",targets:[a],tools:operands.slice(1)});
  const inside_body=mintId();
  if(!id(inside_body)||entities.has(inside_body))return reject("invalidOutputId");
  return ready({type:"split_solid",body:a,cutter:b,inside_body});
}
