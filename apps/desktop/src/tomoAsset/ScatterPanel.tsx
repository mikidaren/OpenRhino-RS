import { useState } from "react";
import { scatter } from "./scatter";
import { scatterSites, type ScatterSelection } from "./scatterSite";
import { useLabels } from "./labels";
import type { Workspace } from "./workspace";

export function ScatterPanel({ w, selection }: { w: Workspace; selection: ScatterSelection }) {
  const { t } = useLabels();
  const [note, report] = useState("");
  const [picks] = selection();
  const path = !!(picks.curve || picks.group?.curves.length);
  return (
    <details className="ta-scatter">
      <summary>{t("配景散布", "Scatter")}</summary>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          const fields = new FormData(e.currentTarget);
          const number = (key: string) => Number(fields.get(key));
          const density = number("density");
          const spacing = number("spacing");
          const seed = number("seed");
          const minScale = number("minScale"),
            maxScale = number("maxScale");
          if (!Number.isFinite(density) || density <= 0 || !Number.isFinite(spacing) || spacing < 0 || !Number.isFinite(seed))
            return report(t("请输入有效的有限数值", "Enter valid finite numbers"));
          if (!Number.isFinite(minScale) || !Number.isFinite(maxScale) || minScale <= 0 || maxScale <= 0)
            return report(t("缩放系数必须为正的有限数值", "Scale bounds must be positive finite numbers"));
          if (minScale > maxScale)
            return report(t("最小缩放不能高于最大缩放", "Minimum scale exceeds maximum"));
          const sites = scatterSites(...selection());
          if (!sites.length)
            return report(t("请先选中路径曲线、面或平面片", "Select a path, face or planar sheet first"));
          const { samples, requested } = scatter(
            sites,
            w.unit,
            {
              density,
              spacing,
              minScale,
              maxScale,
              seed,
              spin: fields.has("spin"),
              align: w.mounting === "surface",
            },
            w.instances.map((i) => i.point),
          );
          if (!samples.length)
            return report(
              requested
                ? t("没有满足最小间距的落点", "No point meets the spacing")
                : t("请提高密度", "Increase density"),
            );
          const added = samples.map((s) => ({
            ...s,
            id: w.focus,
            family: w.focus,
            layer: w.activeLayer,
            mount: w.mount,
            key: crypto.randomUUID(),
          }));
          w.manager = false;
          w.selected = "";
          w.message = t("已放置", "Placed") + " " + added.length + " / " + requested;
          w.commit([...w.instances, ...added]);
        }}
      >
        <small>
          {path ? t("按曲线长度布置", "By path length") : t("按所选面面积布置", "By selected surface area")}
        </small>
        <label>
          {t("密度", "Density")} · {path ? "/m" : "/m²"}
          <input
            required
            type="number"
            name="density"
            step="any"
            min="0.001"
            defaultValue={path ? 0.5 : 0.1}
          />
        </label>
        <label>
          {t("最小间距", "Min spacing")} · m
          <input required type="number" name="spacing" step="any" min="0" defaultValue="1" />
        </label>
        <label>
          {t("最小缩放", "Min scale")}
          <input required type="number" name="minScale" step="any" min="0.001" defaultValue=".85" />
        </label>
        <label>
          {t("最大缩放", "Max scale")}
          <input required type="number" name="maxScale" step="any" min="0.001" defaultValue="1.15" />
        </label>
        <label>
          {t("随机种子", "Seed")}
          <input required type="number" name="seed" defaultValue="1" />
        </label>
        <label>
          {t("随机绕 Z 旋转", "Random Z rotation")}
          <input name="spin" type="checkbox" defaultChecked />
        </label>
        {note && <small role="alert">{note}</small>}
        <button className="ta-primary">{t("散布到当前图层", "Scatter on active layer")}</button>
      </form>
    </details>
  );
}
