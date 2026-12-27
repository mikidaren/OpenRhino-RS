import { useEffect, useState, useSyncExternalStore } from "react";
import type { CSSProperties } from "react";
import { loadRhinoCommandCopy, rhinoCommandCopyReady, RHINO_COMMAND_CATALOG, subscribeRhinoCommandCopy } from "../rhino/commands";

import { t, type AppLanguage } from "../i18n/index";
import { useViewportInteractionProfile } from "../rhino/interactionPreference";

const RHINO_MOUSE: [string, string][] = [
  ["RMB drag", "Orbit in Perspective / Pan in parallel views"],
  ["Shift+RMB drag", "Pan / Orbit — inverse of plain RMB"],
  ["Ctrl+RMB drag", "Dolly zoom (vertical)"],
  ["Ctrl+Shift+RMB drag", "Force rotation in a parallel view"],
  ["Ctrl+Alt+RMB drag", "Rotate the Perspective camera in place"],
  ["Shift+Alt+RMB drag", "Tilt the view around the camera sightline"],
  ["Ctrl+Shift+Alt+RMB drag", "Adjust the Perspective lens; focal length appears in the status bar"],
  ["MMB drag", "Pan (middle-drag), never browser autoscroll"],
  ["MMB click", "Middle-Mouse Popup Toolbar (pin/drag it)"],
  ["RMB click", "Finish/cancel a command or repeat the last one when idle"],
];

const RHINO_MOUSE_ZH: [string, string][] = [
  ["右键拖动", "透视图旋转，平行视图平移"],
  ["Shift+右键拖动", "透视图平移，平行视图旋转"],
  ["Ctrl+右键拖动", "上下拖动缩放"],
  ["Ctrl+Shift+右键拖动", "强制旋转平行视图"],
  ["Ctrl+Alt+右键拖动", "原地旋转透视相机"],
  ["Shift+Alt+右键拖动", "沿相机视线倾斜视图"],
  ["Ctrl+Shift+Alt+右键拖动", "调整透视相机焦距，状态栏显示毫米读数"],
  ["中键拖动", "平移"],
  ["中键单击", "打开快捷工具栏"],
  ["右键单击", "结束或取消当前命令，空闲时重复上一条命令"],
];

const SKETCHUP_MOUSE: [string, string][] = [
  ["MMB drag", "Orbit in Perspective and parallel views"],
  ["Shift+MMB drag", "Pan in Perspective and parallel views"],
  ["RMB click", "When idle: object actions on an unlocked object, view actions on empty space"],
];

const SKETCHUP_MOUSE_ZH: [string, string][] = [
  ["中键拖动", "在透视图和平行视图中旋转"],
  ["Shift+中键拖动", "在透视图和平行视图中平移"],
  ["右键单击", "空闲时，右击未锁定对象显示对象操作，右击空白处显示视图操作"],
];

const MOUSE_SHORTCUTS: [string, string][] = [
  ["LMB drag L→R", "Blue Window box-select (fully inside)"],
  ["LMB drag R→L", "Green Crossing box-select (intersecting)"],
  ["LMB click", "Pick object (Shift = add, Ctrl = remove)"],
  ["Wheel", "Zoom the pane under the cursor"],
];

const MOUSE_SHORTCUTS_ZH: [string, string][] = [
  ["LMB drag L→R", "蓝色窗口框选（完全包含在框内）"],
  ["LMB drag R→L", "绿色交叉框选（与框相交）"],
  ["LMB click", "选取物件（Shift 加选，Ctrl 减选）"],
  ["Wheel", "缩放光标所在的窗格"],
];

const KEYBOARD_SHORTCUTS: [string, string][] = [
  ["Type anywhere", "Seeds the Command: line (Rhino type-to-command)"],
  ["Enter / Space (empty)", "Accept active prompt, otherwise repeat last command"],
  ["Esc", "Cancel command / prompt → close popup → clear selection"],
  ["Delete / Backspace", "Delete selected objects (or the selected Blueprint node)"],
  ["Ctrl+Z", "Undo"],
  ["Ctrl+Y / Ctrl+Shift+Z", "Redo"],
  ["Ctrl+A", "SelAll"],
  ["Ctrl+C", "Copy selection to the model clipboard"],
  ["Ctrl+V", "Paste as offset copy"],
  ["Ctrl+D", "Duplicate selection with an offset"],
  ["Ctrl+H / Ctrl+Alt+H", "Hide / Show"],
  ["Ctrl+Shift+E / Ctrl+Shift+S", "ZoomExtents / ZoomSelected"],
  ["Ctrl+B", "Build (evaluate the Blueprint)"],
  ["Ctrl+,", "Options (Rhino Options dialog)"],
];

const KEYBOARD_SHORTCUTS_ZH: [string, string][] = [
  ["Type anywhere", "任意位置输入：直达 Command: 命令行（Rhino 键入即命令）"],
  ["Enter / Space (empty)", "按 Enter 或 Space 确认当前提示，空闲时重复上一条命令"],
  ["Esc", "取消命令／提示 → 关闭弹窗 → 清除选取"],
  ["Delete / Backspace", "删除所选物件（或所选蓝图节点）"],
  ["Ctrl+Z", "撤销"],
  ["Ctrl+Y / Ctrl+Shift+Z", "重做"],
  ["Ctrl+A", "全选"],
  ["Ctrl+C", "复制所选物件到模型剪贴板"],
  ["Ctrl+V", "以偏移方式粘贴副本"],
  ["Ctrl+D", "带偏移复制所选物件"],
  ["Ctrl+H / Ctrl+Alt+H", "隐藏／显示"],
  ["Ctrl+Shift+E / Ctrl+Shift+S", "缩放至全部／缩放至所选"],
  ["Ctrl+B", "编译（求值蓝图）"],
  ["Ctrl+,", "选项（Rhino 选项对话框）"],
];

function rhinoShortcuts(zh:boolean):[string,string][] {
  const local=(en:string,cn:string)=>zh?cn:en;
  return [
    ...(zh ? KEYBOARD_SHORTCUTS_ZH : KEYBOARD_SHORTCUTS).filter(([key])=>key!=="Ctrl+Shift+E / Ctrl+Shift+S"&&key!=="Ctrl+B"),
    ["Ctrl+Shift+E / Ctrl+Alt+E",local("Zoom extents in the active viewport / all viewports.","缩放至当前视口／全部视口的模型范围。")],
    ["↑ / ↓ / ← / →",local("Focused viewport: rotate Perspective, pan parallel views.","视口聚焦时：旋转透视图，平移平行视图。")],
    ["Shift or Ctrl + arrows",local("Pan the focused model viewport.","Shift 或 Ctrl 加方向键：平移聚焦视口。")],
    ["PageUp / PageDown",local("Zoom in / out.","放大／缩小。")],
    ["Ctrl+PageUp / Ctrl+PageDown",local("Move the Perspective camera forward / backward.","透视相机前移／后移。")],
    ["Shift+PageUp / Shift+PageDown",local("Increase / decrease the Perspective lens length.","增加／缩短透视图相机焦距。")],
    ["Ctrl+Shift+PageUp / PageDown",local("Tilt the view left / right.","向左／向右倾斜视图。")],
    ["Ctrl+F1 / F2 / F3 / F4",local("Desktop: maximize Top / Front / Right / Perspective. Use viewport titles on the web.","桌面版：最大化顶视／前视／右视／透视；网页版请用视口标题。")],
    ["Ctrl+Tab / Ctrl+Shift+Tab",local("Desktop: next / previous model viewport. The web keeps browser tab switching.","桌面版：激活下一个／上一个模型视口；网页版保留浏览器切标签。")],
    [local("Status bar layer", "状态栏图层块"),local("Left click: choose the current layer. Right click: open the Layers panel.","左键切换当前图层；右键打开图层面板。")],
    ["Ctrl+Shift+S",local("Split in the model viewport. Type ZS or ZSA for Zoom Selected.","视口内执行分割。缩放至所选物件请用 ZS 或 ZSA。")],
    ["Ctrl+T",local("Desktop: Trim (web keeps browser new-tab).","桌面版：修剪（Trim）；网页版保留浏览器新建标签。")],
    ["Ctrl+B",local("Build in Blueprint; define a Block in the model viewport.","蓝图聚焦时编译；模型视口聚焦时定义图块。")],
    ["Ctrl+G / Ctrl+Shift+G",local("Group / Ungroup in the model viewport.","模型视口内编组／解除群组。")],
    ["Ctrl+J / Ctrl+X",local("Join / Cut in the model viewport; unsupported exact edits are refused.","模型视口内结合／剪切；不支持的精确编辑会提示。")],
    ["Ctrl+L / Ctrl+Alt+L / Ctrl+Shift+L",local("Lock / Unlock all / Unlock selected.","锁定／全部解锁／解锁所选。")],
    ["Ctrl+Shift+H",local("Show selected objects.","显示所选物件。")],
    ["Ctrl+Alt+W / S / R / G / X",local("Wireframe / Shaded / Rendered / Ghosted / X-Ray.","线框／着色／渲染／半透明／X 光。")],
    ["Ctrl+M / Home / End",local("Maximize or restore the viewport / Undo view / Redo view.","最大化或还原视口／撤销视图／重做视图。")],
    ["Alt / Tab",local("Hold Alt to suspend object snaps; use Tab to lock the current direction when available.","按住 Alt 暂停物件锁点；可用时按 Tab 锁定当前方向。")],
  ];
}

export default function ShortcutsPanel({ lang = "en" }: { lang?: AppLanguage }) {
  useSyncExternalStore(subscribeRhinoCommandCopy, rhinoCommandCopyReady, () => false);
  useEffect(() => { void loadRhinoCommandCopy().catch(() => {}); }, []);
  const profile = useViewportInteractionProfile();
  const zh = lang === "zh-CN";
  const profileName = profile === "sketchup" ? "SketchUp" : "Rhino";
  const navigation = profile === "sketchup"
    ? (zh ? SKETCHUP_MOUSE_ZH : SKETCHUP_MOUSE)
    : (zh ? RHINO_MOUSE_ZH : RHINO_MOUSE);
  const [filter, setFilter] = useState("");
  const q = filter.trim().toLowerCase();
  const match = (s: string) => !q || s.toLowerCase().includes(q);

  const mouse = navigation.filter(([k, d]) => match(`${profileName} ${k} ${d}`))
    .concat((zh ? MOUSE_SHORTCUTS_ZH : MOUSE_SHORTCUTS).filter(([k, d]) => match(`${k} ${d}`)));
  const keys = (profile === "sketchup" ? [
    ...(zh ? KEYBOARD_SHORTCUTS_ZH : KEYBOARD_SHORTCUTS).slice(2),
    ["L / R / C", zh ? "视口聚焦并空闲时：直线 / 矩形 / 圆" : "Focused idle viewport: Line / Rectangle / Circle"],
    ["M / Q / S", zh ? "视口聚焦并空闲时：移动 / 旋转 / 缩放" : "Focused idle viewport: Move / Rotate / Scale"],
    ["P", zh ? "推拉：在未裁切的单透视图中选独立盒体面或直挤出封盖，移动鼠标预览，单击或按 Enter 确认；双击重复上次距离" :
      "Push/Pull in an unclipped single Perspective view: pick a standalone box face or extrusion cap, move to preview, then click or press Enter; double-click repeats last distance"],
    ["K", zh ? "切换 X 光（透视背面边线）显示模式" : "Toggle X-Ray (Back Edges) display mode"],
    ["xN / *N / /N", zh ? "移动或旋转复制后输入：按倍数（x4、*4）或等分（/4）生成阵列副本" :
      "After Move/Rotate+Copy: multiply (x4, *4) or divide (/4) copies into an array"],
    ["→ / ← / ↑", zh ? "直线、折线拾取首点后：锁定世界 X / Y / Z；再按同键解除" :
      "Line / Polyline after the first pick: lock world X / Y / Z; press the same key to unlock"],
    ["Space", zh ? "在视口取消上述工具，不重复上一条命令" : "Cancel these viewport tools without repeating the last command"],
    ["Enter", zh ? "完成可确认的步骤；空闲时重复上一条命令" : "Finish a ready step or repeat the last command when idle"],
    ["A / T / F / B", zh ? "视口聚焦并空闲时：两点圆弧 / 卷尺量距 / 偏移 / 材质桶" : "Focused idle viewport: 2-Point Arc / Tape Measure / Offset / Paint Bucket"],
    ["E / G / Shift+Z", zh ? "视口聚焦时：删除选中 / 成组 / 缩放至全部" : "Focused viewport: Delete selection / Make Group / Zoom Extents"],
    ["Home / End", zh ? "上一个 / 下一个相机视图" : "Previous / Next camera view"],
  ] : rhinoShortcuts(zh)).filter(([k, d]) => match(`${k} ${d}`));
  const aliases = RHINO_COMMAND_CATALOG.filter(
    (s) => s.aliases.length > 0 && match(`${s.name} ${s.aliases.join(" ")} ${s.summary} ${s.shortcut ?? ""}`),
  );
  const specs = RHINO_COMMAND_CATALOG.filter(
    (s) => s.shortcut && match(`${s.name} ${s.shortcut} ${s.summary}`),
  );

  const rowStyle: CSSProperties = {
    display: "grid",
    gridTemplateColumns: "minmax(0, min(128px, 47%)) minmax(0, 1fr)",
    overflowWrap: "anywhere",
    gap: 8,
    padding: "4px 2px",
    borderBottom: "1px solid var(--line)",
    fontSize: 11.5,
    lineHeight: 1.45,
  };
  const headStyle: CSSProperties = {
    fontSize: 10,
    fontWeight: 800,
    letterSpacing: "0.09em",
    textTransform: "uppercase",
    color: "var(--text-3)",
    padding: "10px 2px 4px",
  };

  return (
    <div>
      <div style={{ fontSize: 12, lineHeight: 1.5, marginBottom: 8, color: "var(--text-1)" }}>
        <strong>{zh ? "视图操作习惯" : "Viewport navigation"} · {profileName}</strong>
        <div>{zh ? "切换：" : "Switch: "}{t(lang, "options.title", "Options")} → {t(lang, "options.section.modeling", "Modeling Aids")}</div>
        <div>{profile === "sketchup"
          ? (zh ? "F1–F12 由浏览器或系统处理。" : "F1–F12 are reserved for your browser or system.")
          : (zh ? "网页接管 F2/F3/F6–F10，保留 F5/F11/F12 给浏览器。桌面端可使用更多 Rhino 功能键。"
            : "Web: Rhino uses F2/F3/F6–F10. F5/F11/F12 stay with the browser. Desktop also supports native Rhino keys.")}</div>
        {profile === "sketchup" && <div>{zh
          ? "先单击模型视口，再按单键。要输入命令或别名，请单击命令行。"
          : "Click the model viewport before using single keys. Click the command line to type commands or aliases."}</div>}
      </div>
      <input
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
        placeholder="Search mouse, keys, aliases…"
        aria-label="Search shortcuts and aliases"
        spellCheck={false}
        autoComplete="off"
        style={{
          width: "100%",
          boxSizing: "border-box",
          padding: "6px 9px",
          borderRadius: 7,
          border: "1px solid var(--line-strong)",
          background: "#0d1117",
          color: "var(--text-0)",
          fontSize: 12,
        }}
      />
      {mouse.length > 0 && (
        <>
          <div style={headStyle}>{zh ? "鼠标" : "Mouse"}</div>
          {mouse.map(([k, d]) => (
            <div key={k} style={rowStyle}>
              <span style={{ fontFamily: "var(--mono)", color: "var(--amber)" }}>{k}</span>
              <span style={{ color: "var(--text-1)" }}>{d}</span>
            </div>
          ))}
        </>
      )}
      {keys.length > 0 && (
        <>
          <div style={headStyle}>Keyboard</div>
          {keys.map(([k, d]) => (
            <div key={k} style={rowStyle}>
              <span style={{ fontFamily: "var(--mono)", color: "var(--amber)" }}>{k}</span>
              <span style={{ color: "var(--text-1)" }}>{d}</span>
            </div>
          ))}
        </>
      )}
      {aliases.length > 0 && (
        <>
          <div style={headStyle}>Command Aliases ({aliases.length})</div>
          {aliases.map((s) => (
            <div key={s.name} style={rowStyle}>
              <span style={{ fontFamily: "var(--mono)", color: "#8fe3a8" }}>
                {s.name} <span style={{ color: "var(--text-3)" }}>[{s.aliases.join("] [")}]</span>
              </span>
              <span style={{ color: "var(--text-1)" }}>{s.summary}</span>
            </div>
          ))}
        </>
      )}
      {specs.length > 0 && (
        <>
          <div style={headStyle}>Command Shortcuts</div>
          {specs.map((s) => (
            <div key={s.name} style={rowStyle}>
              <span style={{ fontFamily: "var(--mono)", color: "var(--amber)" }}>
                {s.shortcut}
              </span>
              <span style={{ color: "var(--text-1)" }}>
                {s.name} — {s.summary}
              </span>
            </div>
          ))}
        </>
      )}
      {mouse.length + keys.length + aliases.length + specs.length === 0 && (
        <p style={{ color: "var(--text-2)", fontSize: 12, padding: "10px 2px" }}>
          No shortcuts match “{filter}”.
        </p>
      )}
    </div>
  );
}
