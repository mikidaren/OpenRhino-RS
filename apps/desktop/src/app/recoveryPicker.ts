import type {RecoveryHeader,RecoveryInventory} from "./localRecoveryStorage";

export function selectRecoverySnapshot(inventory:RecoveryInventory,chinese:boolean,intent:()=>boolean):Promise<RecoveryHeader|undefined>{
  if(!intent()||!inventory.items.length)return Promise.resolve(undefined);
  return new Promise(resolve=>{
    const dialog=document.createElement("dialog"),title=document.createElement("h3"),description=document.createElement("p"),list=document.createElement("div"),
      footer=document.createElement("div"),cancel=document.createElement("button"),restore=document.createElement("button");
    title.textContent=chinese?"恢复本地工程":"Recover local project";dialog.setAttribute("aria-label",title.textContent);
    description.textContent=chinese?"请选择工程和快照时间。恢复前会先验证内容，不会覆盖原工程文件。":"Choose a project and snapshot time. The snapshot is validated before restoring and original files are never overwritten.";
    dialog.style.cssText="max-width:min(90vw,620px);width:100%;padding:18px;border:1px solid #7e8794;border-radius:8px;background:#f4f5f7;color:#17202a;font:14px system-ui";
    title.style.margin="0";list.style.cssText="display:flex;flex-direction:column;gap:6px;max-height:55vh;overflow:auto";
    const group=document.createElement("fieldset");group.style.cssText="display:grid;gap:6px;border:0;margin:0;padding:0";
    let selected:RecoveryHeader|undefined;
    for(const item of inventory.items){
      const label=document.createElement("label"),radio=document.createElement("input"),caption=document.createElement("span");
      radio.type="radio";radio.name="recovery-snapshot";radio.value=item.snapshotId;
      radio.onchange=()=>{selected=item;restore.disabled=false;};
      const source=item.source==="native"?(chinese?"桌面应用数据":"Desktop app data"):item.source==="app-cache"?(chinese?"完整资产·应用缓存":"Complete assets · app cache"):(chinese?"浏览器缓存":"Browser storage");
      caption.textContent=`${item.name} · ${new Date(item.savedAt).toLocaleString(chinese?"zh-CN":"en-US")} · ${(item.bytes/1048576).toFixed(2)} MiB · ${source}`;
      label.style.cssText="display:flex;gap:8px;align-items:center;padding:7px;background:white;border:1px solid #d3d9e1;border-radius:4px;cursor:pointer";
      label.append(radio,caption);group.append(label);
    }
    list.append(group);
    footer.style.cssText="display:flex;justify-content:flex-end;gap:10px;margin-top:10px";
    cancel.type=restore.type="button";cancel.textContent=chinese?"取消":"Cancel";restore.textContent=chinese?"验证并恢复":"Validate and restore";restore.disabled=true;
    footer.append(cancel,restore);dialog.append(title,description,list);
    if(inventory.issues.length){
      const details=document.createElement("details"),summary=document.createElement("summary"),issues=document.createElement("ul");
      summary.textContent=chinese?`发现 ${inventory.issues.length} 条恢复存储问题`:`${inventory.issues.length} recovery storage warning(s)`;
      for(const issue of inventory.issues){const row=document.createElement("li");row.textContent=issue;issues.append(row);}
      details.append(summary,issues);dialog.append(details);
    }
    dialog.append(footer);
    let done=false,timer:ReturnType<typeof setInterval>|undefined;
    const finish=(value?:RecoveryHeader)=>{if(done)return;done=true;clearInterval(timer);if(dialog.open)dialog.close();dialog.remove();resolve(value);};
    cancel.onclick=()=>finish();restore.onclick=()=>finish(intent()?selected:undefined);dialog.oncancel=e=>{e.preventDefault();finish();};dialog.onclose=()=>finish();
    dialog.addEventListener("keydown",e=>e.stopPropagation());document.body.append(dialog);
    try{dialog.showModal();cancel.focus();}catch{finish();return;}
    timer=setInterval(()=>{if(!intent())finish();},200);
  });
}
