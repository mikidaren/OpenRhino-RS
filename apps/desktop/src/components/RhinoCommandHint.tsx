import type { ComponentProps } from "react";
import type { AppLanguage } from "../i18n";
import { findCommandSpec } from "../rhino/commands";
import { findCommandTooltipEntry } from "../rhino/commandTooltipCatalog";
import { shortLabelForCommand } from "../rhino/toolbarConfig";
import type { CommandTooltipTier } from "../rhino/commandTooltipCatalogTypes";
import { toolIconHelp } from "../rhino/toolIconHelp";
import { cloneElement } from "react";
import { useRhinoCommandCopy, requestRhinoCommandCopy } from "./commandCopyPresentation";
import { RhinoCommandTooltip } from "./RhinoCommandTooltip";
import { RHINO_MENUS, type MenuEntry } from "./rhinoMenuCatalog";

const zhNames: Record<string,string> = {
  Line:"直线", Polyline:"多重直线", Curve:"控制点曲线", InterpCrv:"内插点曲线",
  Offset:"偏移", Fillet:"曲线圆角", Trim:"修剪", Split:"分割", Box:"立方体",
  ExtrudeCrv:"挤出曲线", PushPull:"推拉", Inset:"面向内偏移", BooleanDifference:"布尔差集",
  Move:"移动", Scale1D:"单轴缩放", Make2D:"创建 2-D 图面", Gumball:"操作轴",
  "4View":"四视窗", Perspective:"透视图", ExportDXF:"导出 DXF", ImportCAD:"导入 CAD",
  Grasshopper:"蓝图", Build:"求解蓝图", New:"新建", Open:"打开", Save:"保存", Import:"导入",
  Help:"命令说明", Options:"选项", Shaded:"着色", Wireframe:"线框", Ghosted:"半透明",
  XRay:"X 光", Rendered:"渲染", Arctic:"极地", Monochrome:"单色", Technical:"工程图",
  Concept:"概念", Artistic:"艺术风格", Pen:"钢笔",
};
const cleanMenuName = (label: string) => label.replace(/\([a-z0-9]\)\s*(?=…|\.{3}|$)/gi, "").replace(/(?:…|\.{3})$/, "").trim();
function nativeLabels(entries: readonly MenuEntry[]) {
  for (const item of entries) {
    if (item.kind === "group") nativeLabels(item.entries);
    else if (item.kind === "item" && item.command) zhNames[item.command] ??= cleanMenuName(item.zh);
  }
}
for (const menu of RHINO_MENUS) nativeLabels(menu.entries);

type Props = {
  command: string;
  language: AppLanguage;
  label?: string;
  tier?: CommandTooltipTier;
  planned?: boolean;
  shortcut?: string;
  /** Toolbars may display a planned source macro, but never reinterpret it. */
  macroOnly?: boolean;
  /** Exact authored variant/control wording; never parsed as a command. */
  description?: string;
  children: ComponentProps<typeof RhinoCommandTooltip>["children"];
};
export function RhinoCommandHint({command, language, label, tier, planned, shortcut, macroOnly, description, children}: Props) {
  const spec = macroOnly ? undefined : findCommandSpec(command);
  const copy = macroOnly ? undefined : findCommandTooltipEntry(command, spec?.name);
  const canonical = copy?.command ?? spec?.name ?? command;
  const fallback = toolIconHelp(command) ?? toolIconHelp(canonical);
  useRhinoCommandCopy(false);
  const demand = !copy && !fallback && !description && Boolean(spec);
  const trigger = demand ? cloneElement(children, {
    onPointerEnter: event => { children.props.onPointerEnter?.(event); requestRhinoCommandCopy(); },
    onFocus: event => { children.props.onFocus?.(event); requestRhinoCommandCopy(); },
  }) : children;
  const detail = description ?? fallback?.[language === "zh-CN" ? 1 : 0] ?? (language === "en" ? spec?.summary || undefined : undefined) ?? label ?? command;
  const fullLabel = label ?? zhNames[canonical] ?? shortLabelForCommand(canonical, "zh-CN");
  return <RhinoCommandTooltip command={canonical} label={fullLabel} language={language}
    tier={tier ?? copy?.tier} planned={planned} aliases={copy?.aliases ?? spec?.aliases}
    shortcut={shortcut ?? spec?.shortcut} category={copy?.category ?? spec?.category}
    description={detail} copy={description ? undefined : language === "zh-CN" ? copy?.zh : copy?.en}>{trigger}</RhinoCommandTooltip>;
}
