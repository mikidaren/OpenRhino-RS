import { useRef } from "react";
import { Ellipsis, X, type LucideIcon } from "lucide-react";
import { t, type AppLanguage } from "../i18n/index";
import { iconForCommand, RIBBON_GROUPS, shortLabelForCommand } from "../rhino/toolbarConfig";
import { isRibbonCommandPlanned } from "../rhino/ribbonAvailability";
import { cadTool } from "./CadIcon";
import { RhinoCommandTooltip } from "./RhinoCommandTooltip";
import { RhinoCommandHint } from "./RhinoCommandHint";
import "./StandardRibbon.css";

type Action = [command:string, en:string, zh:string, icon?:LucideIcon];
const groups: { en:string; zh:string; actions:Action[] }[] = [
  { en:"Project", zh:"项目", actions:[
    ["Open","Open","打开工程",cadTool("openFolder")], ["Import","Import","导入文件"], ["Save","Save","保存",cadTool("saveDisk")],
  ] },
  { en:"Model", zh:"建模", actions:[
    ["Polyline","Polyline","折线"], ["Rectangle","Rectangle","矩形"],
    ["ExtrudeCrv","Extrude","挤出"], ["Box","Box","盒体"],
  ] },
  { en:"Blueprint", zh:"蓝图", actions:[
    ["Grasshopper","Canvas","画布",cadTool("blueprintGh")], ["Build","Build","编译",cadTool("buildRun")],
  ] },
  { en:"DXF", zh:"图纸交换", actions:[
    ["ImportCAD","Import DXF","导入 DXF",cadTool("dxfImport")], ["ExportDXF","DXF: selection first","DXF 选中优先",cadTool("dxfExport")],
  ] },
];
const primary = new Set(groups.flatMap(g => g.actions.map(([cmd]) => cmd)));
const legacy = RIBBON_GROUPS.Standard.map(g => ({
  ...g, commands:g.commands.filter(cmd => !primary.has(cmd)),
}));

export function StandardRibbon({lang,run,exactAuthority,onPlannedCommand}:{lang:AppLanguage;run:(name:string)=>void;exactAuthority?:boolean;onPlannedCommand?:(name:string)=>void}) {
  const more = useRef<HTMLDialogElement>(null);
  const zh = lang === "zh-CN";
  const label = zh ? "更多工具" : "More tools";
  const isPlanned = (cmd: string) => !!exactAuthority && ["Box","Cylinder","Sphere","Cone","Torus","Plane"].includes(cmd) && isRibbonCommandPlanned("Solid", cmd, true);
  const button = ([cmd,en,cn,Icon=iconForCommand(cmd)]:Action) => {
    const planned = isPlanned(cmd);
    return (
      <RhinoCommandHint key={cmd} command={cmd} language={lang} planned={planned}>
        <button type="button" data-command={cmd}
          onClick={e=>{
            if (cmd==="New" && !window.confirm(zh
              ? "清空当前模型的网格和曲线？图层和蓝图将保留。请先保存需要的内容。"
              : "Clear the current meshes and curves? Layers and Blueprint stay. Save any work you need first.")) return;
            if (more.current?.open) more.current.close();
            e.currentTarget.blur();
            if (planned) {
              onPlannedCommand?.(zh
                ? `${cmd}：此命令在当前精确文档模式中暂未启用。`
                : `${cmd}: This command is not yet enabled in exact document mode.`);
            } else {
              run(cmd);
            }
          }}
          aria-disabled={planned || undefined}
          style={planned ? {opacity: 0.4} : undefined}>
          <Icon size={16} strokeWidth={1.7} aria-hidden="true" />
          {zh ? cn : en}
        </button>
      </RhinoCommandHint>
    );
  };
  return <div className="standard-tools" onKeyDown={e=>{
    // Enter and Space activate focused tools; never repeat a modeling command.
    if (e.key==="Enter" || e.key===" ") e.stopPropagation();
  }}>
    {groups.map(g=><div role="group" key={g.en} aria-label={zh ? g.zh : g.en}>
      <span>{zh ? g.zh : g.en}</span>{g.actions.map(button)}
    </div>)}
    <RhinoCommandTooltip command={label} language={lang} description={zh ? "打开更多标准建模、编辑与分析工具。" : "Open additional standard modeling, editing and analysis tools."}><button type="button" aria-haspopup="dialog" onClick={()=>more.current?.showModal()}>
      <Ellipsis size={16} strokeWidth={1.7} aria-hidden="true" />{label}
    </button></RhinoCommandTooltip>
    <dialog ref={more} aria-label={label} onKeyDown={e=>e.stopPropagation()}
      onClick={e=>{if(e.target===e.currentTarget) more.current?.close()}}>
      <div className="standard-tools__sheet">
        <header>{label}
          <RhinoCommandTooltip command={zh ? "关闭" : "Close"} language={lang} description={zh ? "关闭更多工具面板。" : "Close the additional tools panel."}><button type="button" aria-label={zh?"关闭":"Close"} onClick={()=>more.current?.close()}>
            <X size={16} strokeWidth={1.7} aria-hidden="true"/>
          </button></RhinoCommandTooltip>
        </header>
        {groups.slice(1).map(g=><section key={g.en} className="standard-tools__compact">
          <h3>{zh ? g.zh : g.en}</h3>{g.actions.map(button)}
        </section>)}
        {legacy.map(g=><section key={g.label}>
          <h3>{t(lang,"ribbon.group."+g.label.toLowerCase().replace(/[^a-z0-9]/g,""),g.label)}</h3>
          {g.commands.map(cmd=>button([cmd,cmd,shortLabelForCommand(cmd,"zh-CN"),iconForCommand(cmd)]))}
        </section>)}
        <footer>{button(["New","Clear meshes and curves…","清空网格与曲线…",iconForCommand("New")])}</footer>
      </div>
    </dialog>
  </div>;
}
