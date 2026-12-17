import type {ParsedCommand} from "../../rhino/commands";
import {explicitMoveTranslation} from "../../rhino/namedTranslation";
import type {DocSnapshot} from "../types";
import {stageExactDelete,type ExactDeleteScope} from "./exactDelete";
import type {ExactDocumentRegistry} from "./exactDocument";
import {admitMixedOwnerEdit,type MixedEditScope} from "./mixedOwnerEdit";

type ParsedOwnerCommand=Pick<ParsedCommand,"rawArgs"|"hasExplicitArgs"|"inMacro">&{spec:Pick<ParsedCommand["spec"],"name">};
type OwnerCommandHost={
  registry:ExactDocumentRegistry|null;
  read():MixedEditScope;
  blocked():boolean;
  exactPreviewActive():boolean;
  readExactDelete():ExactDeleteScope;
  cancelExactPreview():void;
  commit(patch:Partial<DocSnapshot>):boolean;
  log(kind:"error"|"info"|"result",text:string):void;
  zh:boolean;
};

export function routeMixedOwnerCommand(parsed:ParsedOwnerCommand,ai:boolean,o:OwnerCommandHost):
  "pass"|"handled"|"exact-move" {
  const {name}=parsed.spec,registry=o.registry;
  if(!registry||(name!=="Delete"&&(name!=="Move"||registry.scope!=="mixed")))return "pass";
  const mixed=registry.scope==="mixed";
  const log=(en:string,zh:string,kind:"info"|"error"|"result"="info")=>o.log(kind,name+": "+(o.zh?zh:en));
  if(mixed){
    if(o.blocked()){
      log("wait for the pending exact edit to finish.","请等待正在进行的精确编辑完成。");
      return "handled";
    }
    const start=o.read();
    if(start.scene.exactRegistry!==registry)return "handled";
    // Identify a whole exact owner without adding ordinary eligibility rules
    // to the already-protected exact Move and Delete pipelines.
    const [shellId]=start.meshIds;
    const exactWhole=shellId&&start.meshIds.length===1&&!start.curveIds.length&&!start.component&&registry.get(shellId);
    const route=exactWhole?{kind:"exact" as const,shellId}:admitMixedOwnerEdit(start,name==="Move"?"move":"delete");
    if(route.kind==="ordinary"){
      if(ai||parsed.inMacro){
        log("edit the selected ordinary objects directly, outside AI and macros.","请直接编辑选中的普通对象，暂不支持 AI 或宏。");
        return "handled";
      }
      if(o.exactPreviewActive()){
        log("finish or cancel the exact preview first.","请先完成或取消精确预览。");
        return "handled";
      }
      const delta=name==="Move"&&parsed.hasExplicitArgs?explicitMoveTranslation(parsed.rawArgs):null;
      if(name==="Move"? !delta : parsed.hasExplicitArgs||!!parsed.rawArgs.trim()){
        log(name==="Move"?"enter an explicit world delta, e.g. Move Delta=2,0,0.":"run Delete without arguments.",
          name==="Move"?"请输入明确的世界坐标位移，如 Move Delta=2,0,0。":"请单独运行 Delete。");
        return "handled";
      }
      const patch=route.stage(o.read(),delta??undefined);
      if(!patch){
        log("selection or displacement is no longer valid. Model unchanged.","选区或位移无效。未修改模型。");
        return "handled";
      }
      if(o.commit(patch)){
        const count=start.meshIds.length+start.curveIds.length;
        log(`${name==="Move"?"moved":"removed"} ${count} ordinary object(s). Undo restores them.`,
          `已${name==="Move"?"移动":"删除"} ${count} 个普通对象，可撤销。`,"result");
      }
      return "handled";
    }
    if(route.kind!=="exact"){
      log(route.kind==="blocked"&&route.reason==="mixed-ownership"
        ?"select only ordinary objects or one whole exact solid; don't mix them."
        :"select visible, unlocked ordinary objects or one whole exact solid; face edits are separate.",
      "请只选可见、未锁定的普通对象，或一个完整精确实体。不要混合选择；面编辑请用专用命令。");
      return "handled";
    }
    if(name==="Move"){
      if(!parsed.hasExplicitArgs&&!parsed.inMacro&&!ai)return "exact-move";
      log("start Move on a whole exact solid without arguments for the exact picker.","移动精确实体时请单独运行 Move，使用精确拾点。");
      return "handled";
    }
  }

  // Keep the established exact-Delete stage and cancellation/recheck.
  const scope=o.readExactDelete();
  let patch=stageExactDelete(registry,scope);
  if(!patch){
    log(mixed?"select one visible, unlocked whole exact solid only.":"select visible, unlocked whole exact solids only.",
      "请只选择可见、未锁定的完整精确实体。","error");
    return "handled";
  }
  if(mixed){
    o.cancelExactPreview();
    const next=o.read(),check=o.readExactDelete();
    if(o.blocked()||next.scene.exactRegistry!==registry||check.session!==scope.session||
        check.revision!==scope.revision||check.selectedMeshIds!==scope.selectedMeshIds||check.mixed)return "handled";
    patch=stageExactDelete(registry,check);
    if(!patch)return "handled";
  }
  if(o.commit(patch))log(`removed ${scope.selectedMeshIds.length} exact solid(s). Undo restores them.`,
    `已删除 ${scope.selectedMeshIds.length} 个精确实体，可撤销。`,"result");
  return "handled";
}
