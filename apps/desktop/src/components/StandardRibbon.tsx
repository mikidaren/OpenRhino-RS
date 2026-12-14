import { useRef } from "react";
import {
  Box, Ellipsis, FileDown, FileInput, FileOutput, FolderOpen, PanelsTopLeft,
  Play, RectangleHorizontal, Save, ArrowUpFromLine, Waypoints, X, type LucideIcon,
} from "lucide-react";
import { t, type AppLanguage } from "../i18n/index";
import { iconForCommand, RIBBON_GROUPS, shortLabelForCommand } from "../rhino/toolbarConfig";
import "./StandardRibbon.css";

type Action = [command:string, en:string, zh:string, icon:LucideIcon];
const groups: { en:string; zh:string; actions:Action[] }[] = [
  { en:"Project", zh:"项目", actions:[
    ["Open","Open","打开工程",FolderOpen], ["Import","Import","导入文件",FileInput], ["Save","Save","保存",Save],
  ] },
  { en:"Model", zh:"建模", actions:[
    ["Polyline","Polyline","折线",Waypoints], ["Rectangle","Rectangle","矩形",RectangleHorizontal],
    ["ExtrudeCrv","Extrude","挤出",ArrowUpFromLine], ["Box","Box","盒体",Box],
  ] },
  { en:"Blueprint", zh:"蓝图", actions:[
    ["Grasshopper","Canvas","画布",PanelsTopLeft], ["Build","Build","编译",Play],
  ] },
  { en:"DXF", zh:"图纸交换", actions:[
    ["ImportCAD","Import DXF","导入 DXF",FileDown], ["ExportDXF","DXF: selection first","DXF 选中优先",FileOutput],
  ] },
];
const primary = new Set(groups.flatMap(g => g.actions.map(([cmd]) => cmd)));
const legacy = RIBBON_GROUPS.Standard.map(g => ({
  ...g, commands:g.commands.filter(cmd => !primary.has(cmd)),
}));

export function StandardRibbon({lang,run}:{lang:AppLanguage;run:(name:string)=>void}) {
  const more = useRef<HTMLDialogElement>(null);
  const zh = lang === "zh-CN";
  const label = zh ? "更多工具" : "More tools";
  const dxfHint = zh
    ? "导出 DXF：仅导出选中几何；未选择时导出可见几何。不含文字。"
    : "Export DXF: selected geometry only, or visible geometry if nothing is selected; no text.";
  const button = ([cmd,en,cn,Icon]:Action) => (
    <button key={cmd} type="button" data-command={cmd}
      title={cmd==="ExportDXF" ? dxfHint : zh ? cn+" · "+cmd : en===cmd ? en : en+" · "+cmd}
      onClick={e=>{
        if (cmd==="New" && !window.confirm(zh
          ? "清空当前模型的网格和曲线？图层和蓝图将保留。请先保存需要的内容。"
          : "Clear the current meshes and curves? Layers and Blueprint stay. Save any work you need first.")) return;
        if (more.current?.open) more.current.close();
        e.currentTarget.blur();
        run(cmd);
      }}>
      <Icon size={16} strokeWidth={1.7} aria-hidden="true" />
      {zh ? cn : en}
    </button>
  );
  return <div className="standard-tools" onKeyDown={e=>{
    // Enter and Space activate focused tools; never repeat a modeling command.
    if (e.key==="Enter" || e.key===" ") e.stopPropagation();
  }}>
    {groups.map(g=><div role="group" key={g.en} aria-label={zh ? g.zh : g.en}>
      <span>{zh ? g.zh : g.en}</span>{g.actions.map(button)}
    </div>)}
    <button type="button" aria-haspopup="dialog" onClick={()=>more.current?.showModal()}>
      <Ellipsis size={16} strokeWidth={1.7} aria-hidden="true" />{label}
    </button>
    <dialog ref={more} aria-label={label} onKeyDown={e=>e.stopPropagation()}
      onClick={e=>{if(e.target===e.currentTarget) more.current?.close()}}>
      <div className="standard-tools__sheet">
        <header>{label}
          <button type="button" aria-label={zh?"关闭":"Close"} onClick={()=>more.current?.close()}>
            <X size={16} strokeWidth={1.7} aria-hidden="true"/>
          </button>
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
