import {visibleWorldRect,type MinimapSize,type Point2D,type WorldRect} from "./blueprintReadability";

export type OverviewPanCoverage=Readonly<{rect:WorldRect;size:MinimapSize;zoom:number}>;
export type OverviewPanDecision="defer"|"schedule"|"flush";
function contains(a:WorldRect,b:WorldRect):boolean {
  const ar=a.x+a.width,ab=a.y+a.height,br=b.x+b.width,bb=b.y+b.height;
  return [a.x,a.y,ar,ab,b.x,b.y,br,bb].every(Number.isFinite)&&
    a.x<=b.x&&a.y<=b.y&&ar>=br&&ab>=bb;
}
/** Only a pure pan at the committed overview zoom may reuse materialized
 * coverage. Keep half the original screen-pixel overscan as a guard so a
 * regular pointer frame commits before any newly visible area is missing.
 * A sudden jump outside actual coverage must publish synchronously. */
export function overviewPanDecision(coverage:OverviewPanCoverage|undefined,pan:Point2D,zoom:number,overscanPx:number):OverviewPanDecision {
  if(!coverage||zoom!==coverage.zoom||!Number.isFinite(overscanPx)||overscanPx<=0)return "schedule";
  const visible=visibleWorldRect(pan,zoom,coverage.size);
  const guard=visibleWorldRect(pan,zoom,coverage.size,overscanPx/2);
  if(!visible||!guard)return "schedule";
  if(contains(coverage.rect,guard))return "defer";
  return contains(coverage.rect,visible)?"schedule":"flush";
}
