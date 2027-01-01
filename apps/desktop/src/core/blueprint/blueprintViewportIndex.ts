import type {WorldRect} from "./blueprintReadability";

type Bounds={left:number;right:number;top:number;bottom:number};
type Entry=Bounds&{ordinal:number};
type Branch={bounds:Bounds;left:Node;right:Node};
type Leaf={bounds:Bounds;entries:Entry[]};
type Node=Branch|Leaf;
const isLeaf=(node:Node):node is Leaf=>"entries" in node;
const finite=Number.isFinite;
const overlap=(a:Bounds,b:Bounds)=>a.left<=b.right&&a.right>=b.left&&a.top<=b.bottom&&a.bottom>=b.top;
const contains=(a:Bounds,b:Bounds)=>a.left<=b.left&&a.right>=b.right&&a.top<=b.top&&a.bottom>=b.bottom;
function boundsOf(rect:WorldRect|null|undefined,padded=false):Bounds|undefined{
  if(!rect)return;
  const {x,y,width,height}=rect,r=x+Math.max(0,width),b=y+Math.max(0,height);
  if(![x,y,r,b].every(finite))return;
  // Rect conversion may lose one ulp when adding max-min back to min.
  // Admit conservative candidates, then the existing exact cull predicate
  // makes the final visibility decision. Invalid geometry is never culled.
  const e=padded?8*Number.EPSILON*Math.max(1,Math.abs(x),Math.abs(y),Math.abs(r),Math.abs(b)):0;
  const left=x-e,right=r+e,top=y-e,bottom=b+e;
  if([left,right,top,bottom].every(finite))return {left,right,top,bottom};
}
function union(entries:readonly Entry[]):Bounds{
  let left=Infinity,right=-Infinity,top=Infinity,bottom=-Infinity;
  for(const e of entries){left=Math.min(left,e.left);right=Math.max(right,e.right);top=Math.min(top,e.top);bottom=Math.max(bottom,e.bottom);}
  return {left,right,top,bottom};
}
function build(entries:Entry[]):Node{
  const bounds=union(entries);
  if(entries.length<=16)return {bounds,entries};
  const {left,right,top,bottom}=bounds,splitX=right-left>=bottom-top;
  const middle=splitX?left*.5+right*.5:top*.5+bottom*.5,a:Entry[]=[],b:Entry[]=[];
  for(const e of entries){
    const center=splitX?e.left*.5+e.right*.5:e.top*.5+e.bottom*.5;
    (center<middle?a:b).push(e);
  }
  // Prevent deeply skewed trees on coincident or very long crossing boxes.
  if(Math.min(a.length,b.length)<entries.length/16){const mid=entries.length>>1;return {bounds,left:build(entries.slice(0,mid)),right:build(entries.slice(mid))};}
  return {bounds,left:build(a),right:build(b)};
}

/** Pure presentation broad phase for one immutable projected graph scope.
 * Values and order remain canonical; malformed/unknown rectangles and forced
 * gesture IDs are always candidates. No graph data is edited or discarded. */
export class BlueprintViewportIndex<T extends Readonly<{id:string}>> {
  #root?:Node;
  #unknown:number[]=[];
  #ordinals=new Map<string,number[]>();
  constructor(private readonly rows:readonly T[],rectFor:(row:T)=>WorldRect|undefined){
    const entries:Entry[]=[];
    for(let ordinal=0;ordinal<rows.length;ordinal++){
      const row=rows[ordinal],b=boundsOf(rectFor(row),true),prior=this.#ordinals.get(row.id);
      if(prior)prior.push(ordinal);else this.#ordinals.set(row.id,[ordinal]);
      if(b)entries.push({...b,ordinal});else this.#unknown.push(ordinal);
    }
    if(entries.length)this.#root=build(entries);
  }
  candidates(viewport:WorldRect|null,forced?:ReadonlySet<string>):readonly T[]{
    const view=boundsOf(viewport),root=this.#root;
    if(!view||!root||contains(view,root.bounds))return this.rows;
    const pending=[root],hits=new Set(this.#unknown);
    for(const id of forced??[])for(const ordinal of this.#ordinals.get(id)??[])hits.add(ordinal);
    while(pending.length){
      const node=pending.pop()!;
      if(!overlap(node.bounds,view))continue;
      if(isLeaf(node)){for(const e of node.entries)if(overlap(e,view))hits.add(e.ordinal);}
      else pending.push(node.left,node.right);
    }
    // When an overview contains most of the graph, filtering its existing
    // array avoids sorting essentially the whole graph again.
    if(hits.size>this.rows.length/2)return this.rows;
    return [...hits].sort((a,b)=>a-b).map(i=>this.rows[i]);
  }
}
