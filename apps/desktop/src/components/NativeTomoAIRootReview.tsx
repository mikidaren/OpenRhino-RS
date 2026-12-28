import type {AppLanguage} from "../i18n";
import {reviewCount,reviewRoots,selectedReviewRoot,type NativeAppendReview,type ReviewRoot,type ReviewRoots} from "../app/nativeTomoAiRootReview";
export function NativeTomoAIRootReview({review,language,disabled,picking,setPicking,change}:{review:NativeAppendReview;language:AppLanguage;disabled:boolean;picking:boolean;setPicking:(next:boolean)=>void;change:(roots:ReviewRoots)=>void}){
  const t=(en:string,cn:string)=>language==="zh-CN"?cn:en;
  const toggle=(row:ReviewRoot)=>change(reviewRoots(review.rows,r=>r===row?!selectedReviewRoot(review.roots,r):selectedReviewRoot(review.roots,r)));
  return <fieldset disabled={disabled}><legend>{t("Choose native roots to keep","选择要采纳的原生对象")} ({reviewCount(review.roots)}/{review.rows.length})</legend>
    <small>{t("Only checked roots and their native dependencies are applied, as one undoable edit.","仅采纳勾选对象及其原生依赖，整次编辑可一步撤销。")}</small>
    <div><button type="button" onClick={()=>change(reviewRoots(review.rows,()=>true))}>{t("All","全选")}</button><button type="button" onClick={()=>change(reviewRoots(review.rows,()=>false))}>{t("None","全不选")}</button><button type="button" aria-pressed={picking} onClick={()=>setPicking(!picking)}>{t("Pick in preview","在预览中点选")}</button></div>
    <div style={{maxHeight:180,overflowY:"auto"}}>{review.rows.map(row=><label key={row.kind+":"+row.id} title={row.id}><input type="checkbox" checked={selectedReviewRoot(review.roots,row)} onChange={()=>toggle(row)}/>{row.name} · {row.kind==="instance"?t("Block instance","图块实例"):t("Object","对象")}</label>)}</div>
    {picking&&<small>{t("Click a visible preview root to remove it. Use the checkboxes to restore it. Modeling selection is unchanged.","点击可见预览对象移出采纳范围；通过勾选恢复。建模选区保持不变。")}</small>}
  </fieldset>;
}
