import type { ReactNode } from "react";
import { Box, Crosshair, FolderOpen, Grid2X2, Play, Redo2, Ruler, Save, Scan, Undo2, Workflow } from "lucide-react";
import type { AppLanguage } from "../i18n/index";
import "./SketchupChrome.css";

const groups = [
  [["Open", "打开", "Open", FolderOpen], ["Save", "保存", "Save", Save]],
  [["Undo", "撤销", "Undo", Undo2], ["Redo", "重做", "Redo", Redo2]],
  [["ZoomExtents", "显示全图", "Zoom Extents", Scan], ["Top", "顶视图", "Top", Grid2X2],
    ["Perspective", "透视", "Perspective", Box]],
  [["Distance", "量距", "Measure Distance", Ruler], ["NamedView", "命名视图", "Named Views", Workflow]],
] as const;

const DIALOG_COMMANDS = new Set(["Open", "Save", "NamedView"]);
const focusModelCanvas = () => {
  if (typeof document !== "undefined") {
    document.querySelector<HTMLCanvasElement>('canvas[data-model-viewport="true"]')?.focus({ preventScroll: true });
  }
};

export function SketchupTopToolbar({assetTools,language, onRunCommand, onToggleOsnap, osnap, onToggleKinetic, kineticOpen}: {
  assetTools?:ReactNode; language: AppLanguage; onRunCommand: (command: string) => void; onToggleOsnap: () => void; osnap: boolean;
  onToggleKinetic: () => void; kineticOpen: boolean;
}) {
  const zh=language==="zh-CN";
  return <div className="su-top-tools" role="group" aria-label={zh?"常用工具":"Common tools"}>
    <div className="su-top-tools__actions">
    {groups.map(group=><div className="su-top-tools__group" key={group[0][0]}>
      {group.map(([command,zhLabel,enLabel,Icon])=>{
        const label=zh?zhLabel:enLabel;
        return <button key={command} type="button" title={label} aria-label={label} onClick={()=>{
          onRunCommand(command);
          if(!DIALOG_COMMANDS.has(command))focusModelCanvas();
        }}>
          <Icon size={17} strokeWidth={1.8}/>
        </button>;
      })}
    </div>)}
    <div className="su-top-tools__group">
      <button type="button" title={zh?"对象捕捉":"Object Snap"} aria-label={zh?"对象捕捉":"Object Snap"}
        aria-pressed={osnap} onClick={()=>{onToggleOsnap();focusModelCanvas();}}><Crosshair size={17} strokeWidth={1.8}/></button>
      <button type="button" title={zh?"动态时间线":"Kinetic Timeline"} aria-label={zh?"动态时间线":"Kinetic Timeline"}
        aria-pressed={kineticOpen} onClick={()=>{onToggleKinetic();focusModelCanvas();}}><Play size={17} strokeWidth={1.8}/></button>
    </div>
    {assetTools}</div>
  </div>;
}

export function SketchupStatus({language,prompt,status,measurement,modelAids}: {
  language: AppLanguage; prompt?: string; status?: string; measurement?: string; modelAids: ReactNode;
}) {
  const zh=language==="zh-CN";
  const message=prompt || status || (zh?"选择对象，或从工具栏开始绘图。":"Select an object, or choose a drawing tool.");
  return <footer className="su-status">
    <span className="su-status__message" role="status" title={message}>{message}</span>
    {measurement && <output className="su-status__measurement" aria-live="off" aria-label={zh?"实时测量":"Live measurement"}>{measurement}</output>}
    <details className="su-status__details">
      <summary>{zh?"建模辅助":"Modeling aids"}</summary>
      <div className="su-status__aids">{modelAids}</div>
    </details>
  </footer>;
}
