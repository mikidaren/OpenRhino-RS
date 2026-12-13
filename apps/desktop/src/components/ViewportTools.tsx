import { Axis3d, Check, Grid2X2, Maximize, ScanSearch } from "lucide-react";

type Props = {
  zh: boolean;
  four: boolean;
  gumball: boolean;
  toggleLayout: () => void;
  fitAll: () => void;
  fitSelected: () => void;
};

export function ViewportTools({ zh, four, gumball, toggleLayout, fitAll, fitSelected }: Props) {
  const icon = { size: 14, strokeWidth: 1.8, "aria-hidden": true } as const;
  const layout = four ? (zh ? "恢复单视图" : "Restore single viewport")
    : (zh ? "切换至四视图" : "Show Rhino 4View layout");
  const all = zh ? "显示全部对象 (ZE)" : "Zoom Extents (ZE) — fit all objects";
  const selected = zh ? "聚焦选中对象 (ZS)，未选择时显示全部"
    : "Zoom Selected (ZS) — fit selected objects, or all if none selected";
  return (
    <div className="vp-hud__group vp-navigation" role="group" aria-label={zh ? "视口工具" : "Viewport tools"}
      onKeyDown={e => {
        // Native buttons own these keys, not the global repeat-command shortcut.
        if (e.key === "Enter" || e.key === " ") e.stopPropagation();
      }}
      onClick={e => {
        if (e.detail > 0) (e.target as Element).closest("button")?.blur();
      }}
    >
      <button type="button" className={four ? "vp-pill is-active" : "vp-pill"} aria-pressed={four}
        aria-label={zh ? "四视图" : "4View"} title={layout} onClick={toggleLayout}>
        {four ? <Check {...icon} /> : <Grid2X2 {...icon} />}
        {zh ? "四视图" : "4View"}
      </button>
      <button type="button" className="vp-pill" aria-label={all} title={all} onClick={fitAll}>
        <Maximize {...icon} />{zh ? "显示全部" : "ZE"}
      </button>
      <button type="button" className="vp-pill" aria-label={selected} title={selected} onClick={fitSelected}>
        <ScanSearch {...icon} />{zh ? "聚焦选中" : "ZS"}
      </button>
      {gumball && <span className="vp-navigation__status"
        title={zh ? "Gumball 已开启：拖动箭头移动、圆弧旋转、方块缩放，按住 Shift 等比缩放。拖动中心点设置支点，橙点挤出。"
          : "Gumball on: drag arrows to move, arcs to rotate, squares to scale (Shift = uniform), center to relocate pivot, amber dot to extrude."}>
        <Axis3d {...icon} />Gumball
      </span>}
    </div>
  );
}
