import {prepareAiBoxMetresV2} from "./exactBoxPlanV2";

export type AiExactBoxMetresV2 = Readonly<{unit:"m";width:number;depth:number;height:number}>;
export type AiExactActionResultV2 = "published"|"expired"|"refused"|"unconfirmed";
export type AiExactActionV2 = {
  confirm():Promise<AiExactActionResultV2>;
  cancel():void;
};

export function prepareExactAiActionV2(
  metres:AiExactBoxMetresV2,
  execute:(raw:string,authorized:()=>boolean)=>Promise<string|void>,
  currentWrite:()=>boolean,
  currentDocument:()=>boolean,
):AiExactActionV2|undefined {
  const plan=prepareAiBoxMetresV2(metres);
  if(plan.kind!=="ready")return;
  let used=false,cancelled=false;
  const authorized=()=>!cancelled&&currentWrite()&&currentDocument();
  return {
    cancel:()=>{cancelled=true;},
    async confirm(){
      if(used||!authorized())return "expired";
      used=true;
      try{
        const result=await execute(plan.rawArgs,authorized);
        if(cancelled||!currentDocument())return "expired";
        return result==="published"?"published":result==="quarantined"?"unconfirmed":"refused";
      }catch{return cancelled||!currentDocument()?"expired":"unconfirmed";}
    },
  };
}
