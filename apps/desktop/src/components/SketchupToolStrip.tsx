import { ArrowUpFromLine, Layers, MousePointer2, Trash2 } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { AppLanguage } from "../i18n/index";
import { iconForCommand } from "../rhino/toolbarConfig";

interface Tool { name: string; label: string; key?: string; icon: LucideIcon; run: () => void; active?: boolean }

interface Props {
  language: AppLanguage;
  activeCommand?: string;
  onRunCommand: (name: string) => void;
  onSelect: () => void;
  onLayers: () => void;
  onSketchPushPull?: () => void;
}
export function SketchupToolStrip({ language, activeCommand, onRunCommand, onSelect, onLayers, onSketchPushPull }: Props) {
  const zh = language === "zh-CN";
  const model = (name: string, en: string, cn: string, key?: string) => ({
    name, label: zh ? cn : en, key, icon: iconForCommand(name), run: () => onRunCommand(name), active: activeCommand === name,
  });
  const groups: Array<{ label: string; tools: Tool[] }> = [
    { label: zh ? "选择" : "Selection", tools: [
      { name: "Select", label: zh ? "选择" : "Select", icon: MousePointer2, run: onSelect },
      { name: "Delete", label: zh ? "删除选中对象" : "Delete selection", icon: Trash2, run: () => onRunCommand("Delete") },
    ] },
    { label: zh ? "绘制" : "Draw", tools: [
      model("Line", "Line", "直线", "L"), model("Rectangle", "Rectangle", "矩形", "R"),
      model("Circle", "Circle", "圆", "C"), model("Arc", "Arc", "圆弧"),
    ] },
    { label: zh ? "编辑" : "Edit", tools: [
      ...(onSketchPushPull ? [{ name: "SketchPushPull", label: zh ? "推拉" : "Push/Pull", key: "P", icon: ArrowUpFromLine, run: onSketchPushPull }] : []),
      model("Move", "Move", "移动", "M"), model("Rotate", "Rotate", "旋转", "Q"), model("Scale", "Scale", "缩放", "S"),
    ] },
    { label: zh ? "视图和量测" : "View and measure", tools: [
      model("ZoomExtents", "Zoom extents", "缩放至全部"),
      model("Distance", "Measure distance", "测量距离"),
      { name: "Layers", label: zh ? "图层" : "Layers", icon: Layers, run: onLayers },
    ] },
  ];
  return (
    <nav className="sketchup-tool-strip" aria-label={zh ? "SketchUp 常用工具" : "SketchUp tools"}>
      {groups.map(({ label, tools }) => (
        <div role="group" aria-label={label} key={label} className="sketchup-tool-strip__group">
          {tools.map(({ name, label, icon: Icon, run, ...state }) => (
            <button key={name} type="button" className="sketchup-tool-strip__button"
              title={state.key ? `${label} (${state.key})` : label} aria-label={label}
              aria-pressed={state.active && name !== "ZoomExtents" ? true : undefined}
              onClick={run}>
              <Icon aria-hidden="true" size={17} strokeWidth={1.7} />
            </button>
          ))}
        </div>
      ))}
    </nav>
  );
}
