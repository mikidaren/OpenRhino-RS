import type {EvaluationResult,TriMeshData} from "../../types/blueprint";
export type PreviewPublicationReply =
  | {result:EvaluationResult;generation?:number}
  | {delta:{baseGeneration:number;generation:number;result:EvaluationResult;order:string[]}};

const complete=(r:EvaluationResult)=>r.exactBlueprint?.complete===true&&!r.diagnostics.length;
const orderMatches=(r:EvaluationResult,order:readonly string[])=>{
  const visuals=r.exactBlueprint?.visuals;
  return !!visuals&&visuals.length===order.length&&visuals.every((v,i)=>v.entityId===order[i]);
};
const unique=(ids:readonly string[])=>new Set(ids).size===ids.length;

/** The isolated Worker owns only weak identity tokens, never an additional
 * geometry snapshot. Reuse is proven by the same validated mesh object. */
export class PreviewPublicationSender {
  private tokens=new WeakMap<TriMeshData,number>();
  private nextToken=0;
  private generation=0;
  private prior?:{generation:number;tokens:ReadonlyMap<string,number>};
  reset(){this.prior=undefined;this.tokens=new WeakMap();this.nextToken=0;}
  encode(result:EvaluationResult):PreviewPublicationReply {
    const order=result.meshes.map(mesh=>mesh.id);
    if(!complete(result)||!unique(order)||!orderMatches(result,order)){this.reset();return {result};}
    const generation=++this.generation,prior=this.prior;
    const tokens=new Map<string,number>();
    const changed=result.meshes.filter(mesh=>{
      let token=this.tokens.get(mesh);
      if(token===undefined){token=++this.nextToken;this.tokens.set(mesh,token);}
      tokens.set(mesh.id,token);
      return prior?.tokens.get(mesh.id)!==token;
    });
    this.prior={generation,tokens};
    return prior&&changed.length<result.meshes.length
      ? {delta:{baseGeneration:prior.generation,generation,result:{...result,meshes:changed},order}}
      : {result,generation};
  }
}

/** The host's last accepted Worker reply (including superseded UI builds)
 * is the only delta basis. A missing basis requests an authoritative full
 * replay instead of returning partial or guessed preview geometry. */
export class PreviewPublicationReceiver {
  private prior?:{generation:number;meshes:ReadonlyMap<string,TriMeshData>};
  reset(){this.prior=undefined;}
  accept(reply:PreviewPublicationReply):EvaluationResult|undefined {
    if("result" in reply){
      const {result,generation}=reply,order=result.meshes.map(mesh=>mesh.id);
      this.reset();
      if(generation!==undefined&&Number.isSafeInteger(generation)&&generation>0&&complete(result)&&unique(order)&&orderMatches(result,order))
        this.prior={generation,meshes:new Map(result.meshes.map(mesh=>[mesh.id,mesh]))};
      return result;
    }
    const {baseGeneration,generation,result,order}=reply.delta,prior=this.prior;
    this.reset();
    if(!prior||baseGeneration!==prior.generation||generation!==baseGeneration+1||
       !Number.isSafeInteger(generation)||!complete(result)||!Array.isArray(order)||!unique(order)||!orderMatches(result,order))
      return;
    const changed=new Map(result.meshes.map(mesh=>[mesh.id,mesh]));
    const requested=new Set(order);
    if(changed.size!==result.meshes.length||result.meshes.some(mesh=>!requested.has(mesh.id)))return;
    const meshes:TriMeshData[]=[];
    for(const id of order){
      const mesh=changed.get(id)??prior.meshes.get(id);
      if(!mesh)return;
      meshes.push(mesh);
    }
    this.prior={generation,meshes:new Map(meshes.map(mesh=>[mesh.id,mesh]))};
    return {...result,meshes};
  }
}
