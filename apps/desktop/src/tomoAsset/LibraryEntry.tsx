import { useState } from "react";
import type { Item } from "./archive";
import type { Workspace } from "./workspace";
import { useLabels } from "./labels";

export function LibraryEntry({ w, item }: { w: Workspace; item: Item }) {
  const { label, t, zh } = useLabels();
  const [confirming, ask] = useState(false);
  const { id, file } = item;
  const faces = w.models.get(id)?.triangles;
  const count = w.instances.filter((i) => i.id === id).length;
  const format = new Intl.NumberFormat(zh ? "zh-CN" : "en-US");
  const size =
    file.size < 1048576 ? Math.ceil(file.size / 1024) + " KiB" : (file.size / 1048576).toFixed(1) + " MiB";
  return (
    <>
      <small>
        {size}
        {faces !== undefined && " · " + format.format(faces) + t(" 三角面", " triangles")} · {count}{" "}
        {t("实例", "instances")}
      </small>
      {faces !== undefined && faces * Math.max(count, 1) >= 500000 && (
        <div className="ta-notice" role="status">
          {t(
            "该款合计达 50 万面，光追可能较慢。建议先用实时预览。",
            "500k+ triangles across placements. Preview in real time before tracing.",
          )}
        </div>
      )}
      {w.isLocal(id) && (
        <>
          <label>
            {t("名称", "Name")}
            <input
              key={item.name}
              defaultValue={item.name}
              onBlur={(e) => {
                const value = e.currentTarget.value.trim();
                e.currentTarget.value = value || item.name;
                void w.rename(id, value)?.catch(w.fail);
              }}
              onKeyDown={(e) => {
                if (e.nativeEvent.isComposing) return;
                if (e.key === "Enter") e.currentTarget.blur();
                if (e.key === "Escape") {
                  e.stopPropagation();
                  e.currentTarget.value = item.name;
                  e.currentTarget.blur();
                }
              }}
            />
          </label>
          {count ? (
            <small>
              {t(
                "使用中，删除本地资产前请先移除或替换实例。",
                "In use. Remove or replace the instances before deleting from the library.",
              )}
            </small>
          ) : confirming ? (
            <div className="ta-notice" role="alert">
              {t("从本机资产库删除", "Delete from local library")} “{label(item.name)}”?
              <div className="ta-row">
                <button type="button" onClick={() => ask(false)}>{t("取消", "Cancel")}</button>
                <button type="button" onClick={() => void w.removeLocal(id).catch(w.fail)}>
                  {t("确认删除", "Confirm deletion")}
                </button>
              </div>
            </div>
          ) : (
            <button type="button" onClick={() => ask(true)}>{t("从本机资产库删除", "Delete from local library")}</button>
          )}
        </>
      )}
    </>
  );
}
