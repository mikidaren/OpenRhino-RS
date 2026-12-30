import { simple } from "../core/geometry/planarRing";
import { signedAreaXY } from "../core/geometry/ringArea";

type Point = readonly [number,number,number];

/** The caller supplies original, verified model-space LINEs in a single
 * set of confirmed model units, not blocks, tessellations or projections. */
export interface ModelLineEvidence {
  readonly id: string;
  readonly layer: string;
  readonly start: Point;
  readonly end: Point;
}

export interface ClosedLineLoop {
  layer: string;
  elevation: number;
  /** Counter-clockwise XY, from the lexicographically first point; no repeated closing point. */
  points: readonly Point[];
  /** objectIds[i] is the source of points[i] -> points[(i+1) % n]. */
  objectIds: readonly string[];
  areaModelUnitsSquared: number;
}

export interface ClosedLineLoopsReport {
  loops: ClosedLineLoop[];
  ineligibleLines: number;
  /** Counts are of components (except scopeLimit, which counts whole scopes). */
  rejected: {topology:number; geometry:number; interference:number; checkLimit:number; scopeLimit:number};
}

export const MAX_LOOP_LINE_EDGES = 1024;
export const MAX_LOOP_SCOPE_LINES = 100_000;
const MAX_BROAD_PHASE_CHECKS = 30_000;
const LEAF_SIZE = 16;

type Bounds = {minX:number; minY:number; maxX:number; maxY:number};
type Vertex = {point:Point; edges:Edge[]};
type Edge = Bounds & {id:string; a:Vertex; b:Vertex; seen:boolean};
type Scope = {layer:string; elevation:number; vertices:Map<string,Vertex>; edges:Edge[]; overLimit:boolean};
type IndexNode = Bounds & {children?:readonly [IndexNode,IndexNode]; lo:number; hi:number};
type EdgeIndex = {items:Edge[]; root:IndexNode};

function box(a: Point, b: Point): Bounds {
  return {minX:Math.min(a[0],b[0]),minY:Math.min(a[1],b[1]),maxX:Math.max(a[0],b[0]),maxY:Math.max(a[1],b[1])};
}
const captures = (a:Bounds,b:Bounds) => a.minX<=b.maxX && a.maxX>=b.minX && a.minY<=b.maxY && a.maxY>=b.minY;
const pointOrder = (a:Point,b:Point) => a[0]-b[0] || a[1]-b[1];
const textOrder = (a:string,b:string) => a < b ? -1 : a > b ? 1 : 0;

function indexEdges(edges: readonly Edge[]): EdgeIndex {
  const edgeOrder=(a:Edge,b:Edge) => pointOrder(a.a.point,b.a.point) || pointOrder(a.b.point,b.b.point) || textOrder(a.id,b.id);
  const items = [...edges].sort(edgeOrder);
  function build(lo:number, hi:number):IndexNode {
    const bounds = {minX:Infinity,minY:Infinity,maxX:-Infinity,maxY:-Infinity};
    for (let i=lo; i<hi; i++) {
      const e=items[i];
      bounds.minX=Math.min(bounds.minX,e.minX); bounds.minY=Math.min(bounds.minY,e.minY);
      bounds.maxX=Math.max(bounds.maxX,e.maxX); bounds.maxY=Math.max(bounds.maxY,e.maxY);
    }
    const node={...bounds,lo,hi} as IndexNode;
    if (hi-lo<=LEAF_SIZE) return node;
    const byX=bounds.maxX-bounds.minX >= bounds.maxY-bounds.minY;
    const middle=byX ? bounds.minX*.5+bounds.maxX*.5 : bounds.minY*.5+bounds.maxY*.5;
    const at=(e:Edge) => byX ? e.minX*.5+e.maxX*.5 : e.minY*.5+e.maxY*.5;
    let split=lo;
    for (let i=lo; i<hi; i++) {
      if (at(items[i])<middle) {
        [items[split],items[i]]=[items[i],items[split]];
        split++;
      }
    }
    // Bound recursion when the extents are driven by outliers or long edges.
    // Ties in centre coordinates are broken by the source fingerprint.
    if (Math.min(split-lo,hi-split)<(hi-lo)/8) {
      const sorted=items.slice(lo,hi).sort((a,b)=>at(a)-at(b) || edgeOrder(a,b));
      sorted.forEach((item,i)=>{items[lo+i]=item;});
      split=lo+Math.floor((hi-lo)/2);
    }
    node.children=[build(lo,split),build(split,hi)];
    return node;
  }
  return {items,root:build(0,items.length)};
}

/** Inclusive crossing, contact and collinear overlap. Bounds already
 * intersect. Near-degenerate orientation is treated as ambiguous contact. */
function edgesMeet(e:Edge, other:Edge) {
  function turn(a:Point,b:Point,c:Point) {
    const dx=b[0]-a[0], dy=b[1]-a[1], x=c[0]-a[0], y=c[1]-a[1];
    const s=Math.max(Math.abs(dx),Math.abs(dy),Math.abs(x),Math.abs(y));
    if (!(s>0 && Number.isFinite(s))) return 0;
    const left=(dx/s)*(y/s), right=(dy/s)*(x/s);
    const cross=left-right;
    const slack=32*Number.EPSILON*(Math.abs(left)+Math.abs(right));
    return cross > slack ? 1 : cross < -slack ? -1 : 0;
  }
  const a=e.a.point,b=e.b.point,c=other.a.point,d=other.b.point;
  return turn(a,b,c)*turn(a,b,d)<=0 && turn(c,d,a)*turn(c,d,b)<=0;
}

function foreignContact(index:EdgeIndex, edges: readonly Edge[]) {
  const own=new Set(edges);
  let budget=MAX_BROAD_PHASE_CHECKS;
  for (const target of edges) {
    const pending=[index.root];
    while (pending.length) {
      const node=pending.pop()!;
      if (--budget<0) return "checkLimit";
      if (!captures(target,node)) continue;
      if (node.children) pending.push(node.children[1],node.children[0]);
      else for (let i=node.lo; i<node.hi; i++) {
        if (--budget<0) return "checkLimit";
        const e=index.items[i];
        if (!own.has(e) && captures(target,e) && edgesMeet(target,e)) return "interference";
      }
    }
  }
  return null;
}

/** Strict horizontal boundary evidence only. Distinct layer names/Z levels
 * never join; exact endpoints only. Evidence says nothing about ownership,
 * rooms, walls, holes, hidden geometry, or whether a ring should become a solid.
 * Other same-scope edges touching a proposed boundary invalidate that evidence. */
export function closedLineLoops(lines: readonly ModelLineEvidence[]): ClosedLineLoopsReport {
  const report: ClosedLineLoopsReport = {
    loops:[],ineligibleLines:0,rejected:{topology:0,geometry:0,interference:0,checkLimit:0,scopeLimit:0},
  };
  const scopes=new Map<string,Map<number,Scope>>();
  const idCounts=new Map<string,number>();
  for (const line of lines) {
    if (!line || typeof line !== "object" || typeof (line as { id?: unknown }).id !== "string" ||
        typeof (line as { layer?: unknown }).layer !== "string" || !(line as { layer: string }).layer ||
        !Array.isArray((line as { start?: unknown }).start) || !Array.isArray((line as { end?: unknown }).end) ||
        (line as { start: readonly unknown[] }).start.length < 3 || (line as { end: readonly unknown[] }).end.length < 3) {
      report.ineligibleLines++;
      continue;
    }
    const l = line as ModelLineEvidence;
    idCounts.set(l.id,(idCounts.get(l.id) ?? 0)+1);
    const elevation=l.start[2]===0 ? 0 : l.start[2];
    if (!l.id.trim() || !l.layer || !l.start.every(Number.isFinite) || !l.end.every(Number.isFinite) || l.end[2]!==elevation) {
      report.ineligibleLines++;
      continue;
    }
    let layer=scopes.get(l.layer);
    if (!layer) scopes.set(l.layer,layer=new Map());
    let scope=layer.get(elevation);
    if (!scope) layer.set(elevation,scope={layer:l.layer,elevation,vertices:new Map(),edges:[],overLimit:false});
    if (scope.overLimit) continue;
    if (scope.edges.length===MAX_LOOP_SCOPE_LINES) {
      // Refuse the whole scope and release its partial graph. An omitted
      // line could invalidate even a fully traversable candidate.
      scope.overLimit=true;
      scope.edges=[];
      scope.vertices.clear();
      continue;
    }
    const vertex=(p:Point) => {
      const key=p[0]+","+p[1]; // Round-trip numbers; +0 and -0 are the same point.
      let v=scope.vertices.get(key);
      if (!v) scope.vertices.set(key,v={point:[p[0]||0,p[1]||0,elevation],edges:[]});
      return v;
    };
    let a=vertex(l.start),b=vertex(l.end);
    if (pointOrder(a.point,b.point)>0) [a,b]=[b,a];
    const edge={...box(a.point,b.point),id:l.id,a,b,seen:false};
    scope.edges.push(edge);
    a.edges.push(edge);
    if (b !== a) b.edges.push(edge);
  }

  for (const elevations of scopes.values()) for (const scope of elevations.values()) {
    if (scope.overLimit) { report.rejected.scopeLimit++; continue; }
    let index:EdgeIndex|undefined;
    for (const edge of scope.edges) {
      if (edge.seen) continue;
      const component=[edge];
      edge.seen=true;
      let valid=true, first=edge.a;
      const visited=new Set<Vertex>();
      for (let i=0; i<component.length; i++) {
        const current=component[i];
        if (idCounts.get(current.id)!==1 || current.a===current.b) valid=false;
        for (const v of [current.a,current.b]) {
          if (visited.has(v)) continue;
          visited.add(v);
          if (pointOrder(v.point,first.point)<0) first=v;
          if (v.edges.length!==2) valid=false;
          for (const incident of v.edges) if (!incident.seen) {
            incident.seen=true;
            component.push(incident);
          }
        }
      }
      if (!valid || component.length<3) { report.rejected.topology++; continue; }
      if (component.length>MAX_LOOP_LINE_EDGES) { report.rejected.checkLimit++; continue; }
      const across=(e:Edge,v:Vertex) => e.a===v ? e.b : e.a;
      let vertex=first;
      let next=pointOrder(across(first.edges[0],first).point,across(first.edges[1],first).point)<0
        ? first.edges[0] : first.edges[1];
      const points:Point[]=[], orderedEdges:Edge[]=[];
      do {
        points.push(vertex.point);
        orderedEdges.push(next);
        vertex=across(next,vertex);
        const other = vertex.edges.find((e) => e !== next);
        next = other ?? vertex.edges[0];
      } while (vertex!==first && points.length<component.length);
      if (vertex!==first || points.length!==component.length) { report.rejected.topology++; continue; }

      const scale=points.reduce((r,p)=>Math.max(r,Math.abs(p[0]-first.point[0]),Math.abs(p[1]-first.point[1])),0);
      const local=points.map((p):[number,number]=>[(p[0]-first.point[0])/scale,(p[1]-first.point[1])/scale]);
      const area=signedAreaXY(points);
      if (!(scale>0 && Number.isFinite(scale) && Number.isFinite(area) && area!==0) ||
          Math.abs(signedAreaXY(local))<=1e-12 || !simple(local)) {
        report.rejected.geometry++;
        continue;
      }

      if (scope.edges.length!==component.length) {
        index ??= indexEdges(scope.edges);
        const conflict=foreignContact(index,orderedEdges);
        if (conflict) { report.rejected[conflict]++; continue; }
      }
      if (area<0) {
        points.splice(1,points.length-1,...points.slice(1).reverse());
        orderedEdges.reverse();
      }
      report.loops.push({layer:scope.layer,elevation:scope.elevation,points,
        objectIds:orderedEdges.map(e=>e.id),areaModelUnitsSquared:Math.abs(area)});
    }
  }
  report.loops.sort((a,b)=>textOrder(a.layer,b.layer) || a.elevation-b.elevation || pointOrder(a.points[0],b.points[0]));
  return report;
}
