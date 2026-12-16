import {
  buildCadEndpointAperture,projectCadTopEndpoint,type CadRawTopView,type CadEndpointPick,
} from "./cadEndpointAperture";
import type {RawCadCalibrationEndpoint} from "./calibrateCadByKnownLength";
import type {MixedCadRecord,prepareMixedCadCalibrationSource} from "./mixedCadCalibrationSource";

type XY=readonly [number,number];
type Endpoint=RawCadCalibrationEndpoint;
type MixedLine=Extract<MixedCadRecord,{kind:"LINE"}>;
type Prepared=Pick<Awaited<ReturnType<typeof prepareMixedCadCalibrationSource>>,"source"|"records"|"lineEndpoint">;

export type MixedCadTopFit=Readonly<{rawAnchorXY:XY;anchorSvgXY:XY;svgUnitsPerRawUnit:number}>;
type ClientRect=Readonly<{left:number;top:number;width:number;height:number}>;
type ScreenMatrix=Readonly<{a:number;b:number;c:number;d:number;e:number;f:number}>;
export const MIXED_CALIBRATION_RADIUS_CSS_PX=9;

// Worker-side values only. The protocol exposes an opaque witness ID and
// projected markers, never this endpoint or the source/vertex snapshot.
export type MixedCadEndpointPick=CadEndpointPick;
type PickResult=MixedCadEndpointPick|Readonly<{kind:"none"|"ambiguous"|"invalid-view"|"off-page"}>;
type PairResult=
  | Readonly<{ok:true;endpoints:readonly [Endpoint,Endpoint]}>
  | Readonly<{ok:false;reason:"foreign-pick"|"same-endpoint"|"same-raw-xy"|"different-elevation"}>;
type Page=Readonly<{
  pointer(view:CadRawTopView,pointerCssXY:XY):PickResult;
  named(view:CadRawTopView,ordinal:number,endpoint:0|1):PickResult;
}>;
export type MixedCadPreviewSelection=Readonly<{
  lines:readonly MixedLine[];
  forPage(renderedLineOrdinals:readonly number[]):Page|null;
  pair(a:MixedCadEndpointPick,b:MixedCadEndpointPick):PairResult;
}>;

/** Convert a rendered SVG Top view to its actual CSS aperture. The
 * Worker keeps fit (including raw origin); the matrix/rectangle can be
 * provided as plain numbers from the current SVG, no DOM is required.
 * Pointer coordinates passed later are client minus rect.left/top.
 * Reject rotated, mirrored and non-uniform frames. */
export function mixedCadTopViewport(fit:MixedCadTopFit,rect:ClientRect,m:ScreenMatrix):CadRawTopView|null {
  if (!fit || !rect || !m) return null;
  const {rawAnchorXY,anchorSvgXY,svgUnitsPerRawUnit}=fit;
  if (!Array.isArray(rawAnchorXY) || rawAnchorXY.length!==2 || !Array.isArray(anchorSvgXY) || anchorSvgXY.length!==2 ||
      ![...rawAnchorXY,...anchorSvgXY,svgUnitsPerRawUnit,rect.left,rect.top,rect.width,rect.height,
        m.a,m.b,m.c,m.d,m.e,m.f].every(Number.isFinite) ||
      !(rect.width>0 && rect.height>0 && svgUnitsPerRawUnit>0 && m.a>0 && m.d>0) ||
      m.b!==0 || m.c!==0 || m.a!==m.d) return null;
  const cssPxPerRawUnit=m.a*svgUnitsPerRawUnit;
  // Subtract the client rectangle translation before adding the SVG
  // offset; never add a fractional offset to a huge raw world origin.
  const anchorCssXY:XY=[(m.e-rect.left)+anchorSvgXY[0]*m.a,(m.f-rect.top)+anchorSvgXY[1]*m.d];
  if (!(cssPxPerRawUnit>0 && Number.isFinite(cssPxPerRawUnit)) || !anchorCssXY.every(Number.isFinite)) return null;
  return {rawAnchorXY,anchorCssXY,cssWidth:rect.width,cssHeight:rect.height,cssPxPerRawUnit};
}
function samePoint(a:readonly number[],b:readonly number[]) {
  return a.length===3 && b.length===3 && b.every((n,i)=>Number.isFinite(n) && n===a[i]);
}

/** Create exactly once per byte source and included-layer scope. The
 * caller passes only layers allowed by the underlying exact verifier.
 * Replace this session on source/layer changes, not on canvas resize or
 * paging. A hit on an unrendered line may block an ambiguous pick, but
 * cannot supply evidence itself. ARC/TEXT never enter the endpoint index. */
export function createMixedCadPreviewSelection(prepared:Prepared,includedLayers:readonly string[]):MixedCadPreviewSelection|null {
  if (!prepared || !Array.isArray(includedLayers) || !includedLayers.length) return null;
  const wanted=new Set(includedLayers);
  const present=new Set(prepared.records.map(record=>record.layer));
  if (wanted.size!==includedLayers.length || [...wanted].some(l=>!present.has(l))) return null;

  const lines:MixedLine[]=[], indexRows:Endpoint[]=[];
  const byLine=new Map<number,readonly [Endpoint,Endpoint]>();
  for (const line of prepared.records) {
    if (line.kind!=="LINE" || !wanted.has(line.layer)) continue;
    if (!Number.isSafeInteger(line.ordinal) || line.ordinal<1 || byLine.has(line.ordinal)) return null;
    const a=prepared.lineEndpoint(line.ordinal,0), b=prepared.lineEndpoint(line.ordinal,1);
    if (!a || !b || a.source!==prepared.source || b.source!==prepared.source ||
        a.entityPath.length!==1 || b.entityPath.length!==1 ||
        a.entityPath[0]!==line.ordinal || b.entityPath[0]!==line.ordinal ||
        a.endpoint!==0 || b.endpoint!==1 ||
        !samePoint(a.position,line.start) || !samePoint(b.position,line.end)) return null;
    lines.push(line);
    byLine.set(line.ordinal,[a,b]);
    indexRows.push(a,b);
  }
  if (!lines.length) return null;
  const index=buildCadEndpointAperture(prepared.source,indexRows);
  if (!index) return null;
  const issued=new WeakMap<MixedCadEndpointPick,Endpoint>();

  return Object.freeze({
    lines:Object.freeze(lines),
    forPage(renderedLineOrdinals:readonly number[]):Page|null {
      if (!Array.isArray(renderedLineOrdinals)) return null;
      const visible=new Set(renderedLineOrdinals);
      if (visible.size!==renderedLineOrdinals.length || [...visible].some(id=>!byLine.has(id))) return null;

      function pick(view:CadRawTopView,css:XY,expect?:Endpoint):PickResult {
        const hit=index!.query(view,css,MIXED_CALIBRATION_RADIUS_CSS_PX);
        if (hit.kind!=="unique") return hit;
        const ordinal=hit.endpoint.entityPath[0];
        const canonical=byLine.get(ordinal)?.[hit.endpoint.endpoint];
        if (!canonical || !visible.has(ordinal)) return {kind:"off-page"};
        if (expect && canonical!==expect) return {kind:"none"};
        // Recover the validator's exact receipt. The generic index's
        // copied value is not the nominal source identity required at commit.
        const result=Object.freeze({...hit,endpoint:canonical});
        issued.set(result,canonical);
        return result;
      }
      return Object.freeze({
        pointer(view:CadRawTopView,pointerCssXY:XY) { return pick(view,pointerCssXY); },
        named(view:CadRawTopView,ordinal:number,endpoint:0|1):PickResult {
          if (!visible.has(ordinal) || (endpoint!==0 && endpoint!==1)) return {kind:"off-page"};
          const canonical=byLine.get(ordinal)?.[endpoint];
          if (!canonical) return {kind:"off-page"};
          const css=projectCadTopEndpoint(view,[canonical.position[0],canonical.position[1]]);
          return css ? pick(view,css,canonical) : {kind:"invalid-view"};
        },
      });
    },
    pair(a:MixedCadEndpointPick,b:MixedCadEndpointPick):PairResult {
      const first=issued.get(a), second=issued.get(b);
      if (!first || !second) return {ok:false,reason:"foreign-pick"};
      if (first===second) return {ok:false,reason:"same-endpoint"};
      if (first.position[0]===second.position[0] && first.position[1]===second.position[1])
        return {ok:false,reason:"same-raw-xy"};
      if (first.position[2]!==second.position[2]) return {ok:false,reason:"different-elevation"};
      return {ok:true,endpoints:Object.freeze([first,second] as const)};
    },
  });
}
