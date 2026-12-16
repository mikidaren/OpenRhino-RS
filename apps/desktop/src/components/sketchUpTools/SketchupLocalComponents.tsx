import type {AppLanguage} from "../../i18n";

export type LocalComponentMenu = {
  entries:readonly {label:string;members:number;available:boolean}[];
  canCreate:boolean;
  create:()=>void;
  choose:(index:number)=>void;
};

export function SketchupLocalComponents({language,menu,close}:{
  language:AppLanguage;menu:LocalComponentMenu;close:()=>void;
}){
  const label=(en:string,zh:string)=>language==="zh-CN"?zh:en;
  return <>
    <p className="su-component-note">{label("Local project definitions only. Choose one, then pick its insertion point in the model.","仅显示本工程定义。选定后，请在模型中拾取插入点。")}</p>
    {menu.entries.length ? <ul aria-label={label("Local component definitions","本工程组件定义")} className="su-component-list">
      {menu.entries.map(({label:name,members,available},index)=><li key={index}>
        <button type="button" className="su-component-row" disabled={!available}
          aria-description={available?label(`${members} mesh member(s)`,`${members} 个网格成员`)
            :label("Unavailable in this placement mode: requires one uniquely named, ordinary mesh-only definition.","此放置模式不可用：需要名称唯一且只含普通网格的定义。")}
          onClick={()=>{close();menu.choose(index);}}>{name}<small aria-hidden="true">{members}</small></button>
      </li>)}
    </ul> : <p>{label("This project has no component definitions yet.","本工程还没有组件定义。")}</p>}
    <div className="su-component-actions">
      <button type="button" disabled={!menu.canCreate} aria-description={label("Keep the selected objects in place and retain each material.","原地保留选中对象及各自材质。")}
        onClick={()=>{close();menu.create();}}>
        {label("Create from selection","从选中对象创建")}
      </button>
      <button type="button" onClick={close}>{label("Cancel","取消")}</button>
    </div>
  </>;
}
