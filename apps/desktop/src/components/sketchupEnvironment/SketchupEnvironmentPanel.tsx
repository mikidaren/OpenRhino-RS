import {SkyControls} from "../../viewport/hdri";
import {ArrowLeft,ArrowRight,House,ImageOff,Plus} from "lucide-react";
import {useEffect,useId,useState} from "react";
import {ENVIRONMENTS,FIRST_COLLECTION,chooseEnvironment,environmentRenderPatch,moveEnvironmentCollection,
  type EnvironmentCollection,type SketchEnvironmentBaseline,type SketchEnvironmentSettings} from "./settings";
import {LandscapeThumbnail} from "./LandscapeThumbnail";
import "./environment.css";

export {DEFAULT_SKETCH_ENVIRONMENT,environmentRenderPatch,environmentSettingsFromOptions,
  isSketchUpEnvironmentPresetId} from "./settings";
export type {SketchEnvironmentBaseline,SketchEnvironmentPresetId,SketchEnvironmentSettings} from "./settings";

type Props = {
  settings:SketchEnvironmentSettings;
  onChange:(settings:SketchEnvironmentSettings)=>void;
  baseline?:SketchEnvironmentBaseline;
  zh?:boolean;
};
type Recipe = Readonly<{name:string;settings:SketchEnvironmentSettings}>;

/** Controlled SketchUp-style environment tray; the host owns scene options. */
export function SketchupEnvironmentPanel({settings,onChange,baseline,zh=false}:Props){
  const tr=(en:string,cn:string)=>zh?cn:en;
  const [tab,setTab]=useState<"select"|"edit">("select");
  const [nav,setNav]=useState(FIRST_COLLECTION);
  const [recipes,setRecipes]=useState<readonly Recipe[]>([]);
  const [activeRecipe,setActiveRecipe]=useState<Recipe|null>(null);
  const preset=ENVIRONMENTS.find(item=>item.id===settings.presetId);
  const title=preset ? (zh?preset.zh:preset.en) : tr("No environment","无环境预设");
  const [name,setName]=useState(title);
  const [announcement,setAnnouncement]=useState("");
  useEffect(()=>{setName(activeRecipe?.name??title);},[title,activeRecipe]);
  const source=environmentRenderPatch(settings);
  const scope=nav.entries[nav.index];
  const categories:readonly [EnvironmentCollection,string][]=[
    ["all",tr("All environments","所有环境")],["sky",tr("Sky","天空")],["landscape",tr("Landscapes","风景")],
    ["studio",tr("Studio","工作室")],["mine",tr("My presets","我的预设")],
  ];
  const shown=ENVIRONMENTS.filter(item=>scope==="all" || item.collection===scope);
  const route=(next:EnvironmentCollection|number)=>setNav(previous=>moveEnvironmentCollection(previous,next));
  const usableName=name.trim().replace(/[\u0000-\u001f\u007f]/g,"");
  const rowId=useId();
  function add(){
    if(!usableName || recipes.length>=24) return;
    const recipe={name:usableName,settings:{...settings}};
    setRecipes(previous=>[...previous,recipe]);
    setActiveRecipe(recipe);
    setAnnouncement(tr(`Added ${usableName} to My presets.`,`已将 ${usableName} 添加到我的预设。`));
    setTab("select");
    route("mine");
  }
  return <section className="tomo-su-environment" aria-label={tr("Environment tray","环境托盘")}
    data-environment-preset={settings.presetId}>
    <SkyControls zh={zh}/>
    <div className="tomo-su-environment__stage">
      <label className="tomo-su-environment__exposure" title={tr("Exposure","曝光")}>
        <span aria-hidden="true">+</span>
        <input aria-label={tr("Exposure","曝光")} aria-orientation="vertical" type="range" min="0.2" max="2.5" step="0.05"
          value={source.render.exposure} onChange={event=>onChange({...settings,exposure:Number(event.target.value)})}/>
        <span aria-hidden="true">−</span>
      </label>
      <div className="tomo-su-environment__preview" role="img" aria-label={activeRecipe?.name??title}>
        {preset ? <LandscapeThumbnail panorama={preset}/> : <ImageOff aria-hidden="true" strokeWidth={1.2} size={35}/>}
      </div>
    </div>
    <label className="tomo-su-environment__direction" title={tr("Sun direction","太阳方向")}>
      <span aria-hidden="true">↔</span>
      <input aria-label={tr("Sun direction","太阳方向")} type="range" min="0" max="360" step="1"
        value={source.render.sunAzimuthDeg} onChange={event=>onChange({...settings,sunAzimuthDeg:Number(event.target.value)})}/>
      <output>{source.render.sunAzimuthDeg}°</output>
    </label>
    <div className="tomo-su-environment__name">
      <input aria-label={tr("Environment name","环境名称")} value={name} maxLength={48}
        onChange={event=>setName(event.target.value)}/>
      <button type="button" title={tr("Add environment preset","添加环境预设")}
        aria-label={tr("Add environment preset","添加环境预设")} disabled={!usableName||recipes.length>=24} onClick={add}>
        <Plus aria-hidden="true" size={15}/>
      </button>
    </div>
    <div role="tablist" aria-label={tr("Environment mode","环境模式")} className="tomo-su-environment__tabs">
      {(["select","edit"] as const).map(value=><button type="button" role="tab" key={value}
        id={`${rowId}-${value}`} aria-controls={`${rowId}-panel`} aria-selected={tab===value}
        tabIndex={tab===value?0:-1}
        onKeyDown={event=>{
          if(!["ArrowLeft","ArrowRight","Home","End"].includes(event.key)) return;
          event.preventDefault();
          const next=event.key==="Home" ? "select" : event.key==="End" ? "edit" : value==="select" ? "edit" : "select";
          setTab(next);
          document.getElementById(`${rowId}-${next}`)?.focus();
        }}
        onClick={()=>setTab(value)}>{value==="select" ? tr("Select","选择") : tr("Edit","编辑")}</button>)}
    </div>
    <div id={`${rowId}-panel`} role="tabpanel" aria-labelledby={`${rowId}-${tab}`}>
      {tab==="select" ? <>
        <div className="tomo-su-environment__toolbar">
          <button type="button" aria-label={tr("Previous environment collection","上一个环境分类")}
            disabled={nav.index===0} onClick={()=>route(-1)}><ArrowLeft aria-hidden="true" size={15}/></button>
          <button type="button" aria-label={tr("Next environment collection","下一个环境分类")}
            disabled={nav.index===nav.entries.length-1} onClick={()=>route(1)}><ArrowRight aria-hidden="true" size={15}/></button>
          <button type="button" aria-label={tr("All environment collections","环境分类主页")}
            onClick={()=>route("all")}><House aria-hidden="true" size={15}/></button>
          <select aria-label={tr("Environment collection","环境分类")} value={scope}
            onChange={event=>route(event.target.value as EnvironmentCollection)}>
            {categories.map(([value,label])=><option key={value} value={value}>{label}</option>)}
          </select>
        </div>
        <div className="tomo-su-environment__catalog" role="group" aria-label={tr("Environment presets","环境预设")}>
          {scope==="all" && <button type="button" aria-label={tr("No environment","无环境预设")}
            aria-pressed={settings.presetId==="none" && !activeRecipe} onClick={()=>{
              setActiveRecipe(null);setAnnouncement("");onChange(chooseEnvironment(settings,"none",baseline));
            }}>
            <span className="tomo-su-environment__thumbnail tomo-su-environment__thumbnail--empty"><ImageOff aria-hidden="true" size={19}/></span>
            <span>{tr("None","无")}</span>
          </button>}
          {shown.map(item=><button key={item.id} type="button" aria-pressed={settings.presetId===item.id && !activeRecipe}
            title={zh?item.zh:item.en} onClick={()=>{
              setActiveRecipe(null);setAnnouncement("");onChange(chooseEnvironment(settings,item.id));
            }}>
            <span className="tomo-su-environment__thumbnail"><LandscapeThumbnail panorama={item}/></span>
            <span>{zh?item.zh:item.en}</span>
          </button>)}
          {scope==="mine" && recipes.map((recipe,index)=>{
            const panorama=ENVIRONMENTS.find(item=>item.id===recipe.settings.presetId);
            return <button key={index} type="button" title={recipe.name} aria-pressed={activeRecipe===recipe}
              onClick={()=>{setActiveRecipe(recipe);setAnnouncement("");onChange(recipe.settings);}}>
              <span className="tomo-su-environment__thumbnail" style={{background:environmentRenderPatch(recipe.settings).appearance.viewportBgTop}}>
                {panorama && <LandscapeThumbnail panorama={panorama}/>}</span><span>{recipe.name}</span>
            </button>;
          })}
        </div>
        {scope==="mine" && !recipes.length && <p>{tr("No saved presets in this tray.","此托盘尚无已添加的预设。")}</p>}
      </> : <div className="tomo-su-environment__edit">
        <label>{tr("Viewport background","视口背景")} <input aria-label={tr("Viewport background","视口背景")} type="color"
          disabled={settings.presetId==="none"} value={source.appearance.viewportBgTop}
          onChange={event=>onChange({...settings,backgroundTop:event.target.value})}/></label>
        <label>{tr("Light style","光照样式")} <select aria-label={tr("Light style","光照样式")}
          disabled={settings.presetId==="none"} value={source.render.envStyle}
          onChange={event=>onChange({...settings,envStyle:event.target.value as SketchEnvironmentSettings["envStyle"]})}>
          <option value="studio">{tr("Studio","工作室")}</option><option value="sky">{tr("Clear sky","晴空")}</option>
          <option value="overcast">{tr("Overcast","阴天")}</option>
        </select></label>
        <p>{tr("Illustrated previews. Presets change viewport display settings; they do not load HDR images.",
          "缩略图为示意图。预设只改变视口显示参数，不加载 HDR 图像。")}</p>
      </div>}
    </div>
    <p className="tomo-su-environment__status" role="status">{announcement}</p>
  </section>;
}
