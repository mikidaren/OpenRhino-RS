import {readNativeTomoAiInspection,subscribeNativeTomoAiInspection} from "../../app/nativeTomoAiInspectionV2";
import { Eye, EyeOff, MoreHorizontal, Pencil, Plus, Search } from "lucide-react";
import { useRef, useState, useSyncExternalStore } from "react";
import type { RhinoLayerPanelProps } from "../RhinoLayerPanel";
import "./SketchUpTags.css";

export type SketchUpTagsProps=Pick<RhinoLayerPanelProps,"layers"|"activeLayer"|"language"|"onSelectActiveLayer"|
  "onToggleVisible"|"onToggleLocked"|"onChangeColor"|"onAddLayer"|"onDeleteLayer"|"onSelectLayerObjects"|"onIsolateLayer">;

function tagColorHex(color:string) {
  if(/^#[0-9a-f]{6}$/i.test(color))return color;
  if(/^#[0-9a-f]{3}$/i.test(color))return "#"+[...color.slice(1)].map(c=>c.repeat(2)).join("");
  const rgb=color.match(/^rgb\(\s*(\d+),\s*(\d+),\s*(\d+)\s*\)$/);
  return rgb?"#"+rgb.slice(1).map(c=>Math.min(255,Number(c)).toString(16).padStart(2,"0")).join(""):"#aab6c2";
}

export function SketchUpTags({layers,activeLayer,language,onSelectActiveLayer,onToggleVisible,onToggleLocked,onChangeColor,onAddLayer,
  onDeleteLayer,onSelectLayerObjects,onIsolateLayer}:SketchUpTagsProps) {
  const zh=language==="zh-CN";
  const review=useSyncExternalStore(subscribeNativeTomoAiInspection,readNativeTomoAiInspection,()=>undefined);
  const [filter,setFilter]=useState(""),[create,setCreate]=useState(false),[name,setName]=useState("");
  const [more,setMore]=useState<string|null>(null);
  const addButton=useRef<HTMLButtonElement>(null);
  const menuButton=useRef<HTMLButtonElement>(null);
  const nameTaken=layers.some(layer=>layer.name.toLowerCase()===name.trim().toLowerCase());
  const display=(id:string)=>zh&&id==="Default"?"默认":id;
  const q=filter.trim().toLowerCase();
  const shown=layers.filter(l=>l.name.toLowerCase().includes(q)||display(l.name).toLowerCase().includes(q));
  const closeCreate=()=>{setCreate(false);setName("");addButton.current?.focus();};
  return <div className="tomo-su-tags" onKeyDown={e=>{
    if(e.key!=="Escape"||(!create&&!more))return;
    e.stopPropagation();e.preventDefault();
    if(create)closeCreate();else {setMore(null);menuButton.current?.focus();}
  }}>
    <div className="tomo-su-tags__bar">
      <button type="button" ref={addButton} onClick={()=>{setCreate(!create);setMore(null);}} aria-expanded={create}>
        <Plus size={15}/><span>{zh?"新建":"Add Tag"}</span>
      </button>
      <label className="tomo-su-tags__filter">
        <Search size={14} aria-hidden="true"/>
        <input type="search" value={filter} onChange={e=>{setFilter(e.target.value);setMore(null);}}
          aria-label={zh?"查找图层":"Filter tags"} placeholder={zh?"查找图层":"Filter tags"}/>
      </label>
    </div>
    {create&&<form className="tomo-su-tags__new" onSubmit={e=>{
      e.preventDefault();if(!name.trim()||nameTaken)return;
      onAddLayer(name.trim());setFilter("");closeCreate();
    }}>
      <input autoFocus required aria-label={zh?"新图层名称":"New tag name"} placeholder={zh?"图层名称":"Tag name"}
        aria-invalid={nameTaken} value={name} onChange={e=>setName(e.target.value)}/>
      <button type="submit" disabled={!name.trim()||nameTaken}>{zh?"添加":"Add"}</button>
      {nameTaken&&<small role="status">{zh?"图层名已存在":"Tag name already exists"}</small>}
    </form>}
    <ul className="tomo-su-tags__list" aria-label={zh?"图层列表":"Tag list"}>
      {shown.map(layer=>{
        const id=layer.name,label=display(id),active=id===activeLayer,expanded=more===id;
        const current=zh?`${label}：当前图层`:`${label}: current tag`;
        const activate=zh?`设为当前图层：${label}`:`Make ${label} current`;
        const shown=review?.byName[id]??layer.visible;
        const visible=shown?(zh?`隐藏 ${label}`:`Hide ${label}`):(zh?`显示 ${label}`:`Show ${label}`);
        const details=zh?`${label}：更多操作`:`More actions for ${label}`;
        const setCurrent=()=>onSelectActiveLayer(id);
        return <li key={id} onContextMenu={e=>{e.preventDefault();setMore(id);e.currentTarget.querySelector<HTMLButtonElement>(".tomo-su-tags__more")?.focus();}}>
          <div className="tomo-su-tags__row" data-current={active?"true":undefined}>
            <button type="button" aria-label={visible} title={visible} onClick={()=>onToggleVisible(id)}>
              {shown?<Eye size={15}/>:<EyeOff size={15}/>}
            </button>
            <button type="button" className="tomo-su-tags__name" title={label} onClick={setCurrent} aria-current={active?"true":undefined}>{label}</button>
            <button type="button" className="tomo-su-tags__pencil" aria-label={active?current:activate}
              title={active?current:activate} onClick={setCurrent}><Pencil size={13}/></button>
            <button type="button" className="tomo-su-tags__more" ref={expanded?menuButton:undefined}
              aria-label={details} aria-expanded={expanded} title={details} onClick={()=>setMore(expanded?null:id)}>
              <MoreHorizontal size={16}/>
            </button>
          </div>
          {expanded&&<div role="group" aria-label={details} className="tomo-su-tags__details">
            {onSelectLayerObjects&&<button type="button" onClick={()=>{onSelectLayerObjects(id);setMore(null);}}>{zh?"选择图层对象":"Select objects"}</button>}
            {onIsolateLayer&&<button type="button" onClick={()=>{onIsolateLayer(id);setMore(null);}}>{zh?"隔离图层":"Isolate"}</button>}
            <button type="button" onClick={()=>{onToggleLocked(id);setMore(null);}}>{layer.locked?(zh?"解锁":"Unlock"):(zh?"锁定":"Lock")}</button>
            <label className="tomo-su-tags__color">{zh?"颜色":"Color"}
              <input type="color" aria-label={zh?`${label} 颜色`:`${label} color`} value={tagColorHex(layer.color)}
                onChange={e=>onChangeColor(id,e.target.value)}/>
            </label>
            {id!=="Default"&&<button type="button" onClick={()=>{onDeleteLayer(id);setMore(null);}}>{zh?"删除图层":"Delete tag"}</button>}
          </div>}
        </li>;
      })}
    </ul>
    {shown.length===0&&<div className="tomo-su-tags__empty" role="status">{zh?"没有匹配的图层":"No matching tags"}</div>}
  </div>;
}
