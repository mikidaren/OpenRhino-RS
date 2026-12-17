import type {SubObjectSelection as Pick} from "../../types/blueprint";
import {subdivisionEdgeKey as key,type SubDCage} from "../../core/geometry/subdKey";
import {classifySubDEdges} from "../../core/geometry/subdEdgeTypes";
import type {MeasurementUnit} from "../../core/measurement";
import {guardMotion} from "./moveSubDGuarded";

/** Pending picks only. The command rechecks the live document and evaluates
 * the exact same ordered control chain as the numbered syntax on Enter. */
export class GuardedEdgePick {
  readonly kind="edge";
  items:Pick[]=[];
  private readonly boundary=new Map<string,boolean>();
  private path:number[]=[];
  private moving="";
  constructor(readonly id:string,readonly cage:SubDCage,private raw:string,unit:MeasurementUnit,
    private zh:boolean,private submit:(raw:string)=>void){
    const {fields,bad}=guardMotion(raw,unit,zh);
    if(fields.has("edge")||fields.has("protect")) bad();
    const topology=classifySubDEdges([id],new Map([[id,cage]]));
    if(!topology.ok) throw Error(zh?"控制笼无效。":topology.error);
    for(const e of topology.edges) this.boundary.set(key(...e.vertices),e.type==="Boundary");
  }
  get prompt(){
    if(!this.items.length) return this.zh?"点选一条要移动的控制边。Esc 取消。":"Pick one control edge to move. Esc cancels.";
    if(!this.path.length) return this.zh?"青色为移边。再点选同一物体上要保护的第一条裸边。":"Moving edge in cyan. Pick the first naked edge to protect on the same object.";
    const n=this.path.length-1;
    return this.zh?`已选 ${n} 条保护边。沿末端继续点选，Enter 确认，退格撤回，Esc 取消。`:
      `${n} protected. Continue from the end, Enter accepts, Backspace removes last, Esc cancels.`;
  }
  pick(item:Pick|null){
    const c=item?.controlComponent;
    if(!item || item.meshId!==this.id || c?.kind!=="edge" || !this.boundary.has(key(...c.vertices)))
      throw Error(this.zh?"必须点选同一物体的控制边。":"Pick a control edge on the same object.");
    const [a,b]=c.vertices, k=key(a,b);
    if(!this.items.length) this.moving=k;
    else {
      const invalid=()=>{throw Error(this.zh?"保护边须为另一条连续、不重复的开放裸边链。":"Protect a distinct continuous open chain of naked edges.");};
      if(k===this.moving || !this.boundary.get(k) || this.path.length>=4097) invalid();
      if(!this.path.length) this.path=[a,b];
      else {
        if(this.path.length===2 && (this.path[0]===a || this.path[0]===b)) this.path.reverse();
        const end=this.path[this.path.length-1], next=a===end?b:a;
        if((a!==end && b!==end) || this.path.includes(next)) invalid();
        this.path.push(next);
      }
    }
    this.items=[...this.items,{...item,chainSeed:this.items.length===0}];
  }
  back(){
    this.items=this.items.slice(0,-1);
    if(this.items.length<2) this.path=[];
    else this.path.pop();
  }
  accept(){
    const edge=this.items[0]?.controlComponent;
    if(edge?.kind!=="edge" || this.path.length<2)
      throw Error(this.zh?"需要移边和保护边。":"Both a moving edge and a protected chain are required.");
    this.submit(this.raw+" Edge="+edge.vertices.join(":")+" Protect="+this.path.join(":"));
  }
}
