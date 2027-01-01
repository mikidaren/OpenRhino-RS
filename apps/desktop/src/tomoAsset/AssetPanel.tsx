import { ScatterPanel } from "./ScatterPanel";
import type { ScatterSelection } from "./scatterSite";
import { LibraryEntry } from "./LibraryEntry";
import { assetMessage, AssetZh, useLabels } from "./labels";
import { FinishEditor } from "./FinishEditor";
import { useState, useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { Boxes, FolderOpen, Star, X, Undo2, Redo2, Plus } from "lucide-react";
import { type Workspace, useWorkspace } from "./workspace";
import { dragType } from "./viewport";
import { defaultMount } from "./model";
import type { Item, Point } from "./archive";
import "./panel.css";
type Props = { w: Workspace };
function open(w: Workspace) {
  w.manager = true;
  w.start();
  w.notify();
}
export function AssetTools({ w }: Props) {
  useWorkspace(w);
  return (
    <button
      title="TOMO Asset"
      style={{ width: "auto", display: "flex", gap: 6, paddingInline: 9 }}
      aria-pressed={w.strip}
      onClick={() => {
        w.strip = !w.strip;
        w.notify();
      }}
      onDoubleClick={() => {
        w.strip = true;
        open(w);
      }}
    >
      <Boxes size={17} />
      TOMO Asset
    </button>
  );
}
function arm(w: Workspace, id: string) {
  w.copying = w.moving = false;
  w.selected = "";
  w.boxing = false;
  w.armed = w.focus = id;
  w.manager = false;
  w.notify();
}
function Tile({ item, w, manage }: { item: Item; w: Workspace; manage: boolean }) {
  const { zh, t, label } = useLabels();
  const { id } = item;
  const name = label(item.name);
  const ref = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const io = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        void w.load(id);
        io.disconnect();
      }
    });
    io.observe(ref.current!);
    return () => io.disconnect();
  }, [w, id]);
  const m = w.models.get(id);
  return (
    <button
      type="button"
      ref={ref}
      className="ta-tile"
      title={name}
      aria-pressed={id === w.focus}
      draggable={!manage && !!m}
      onDragStart={(e) => {
        e.dataTransfer.setData(dragType, id);
        e.dataTransfer.effectAllowed = "copy";
      }}
      onClick={() => {
        if (manage) {
          w.focus = id;
          w.notify();
        } else if (m) arm(w, id);
      }}
    >
      {m ? <img draggable={false} src={m.thumb} alt="" /> : <Boxes size={18} />}
      <span>
        {item.favorite ? "★ " : ""}
        {name}
      </span>
    </button>
  );
}
function Grid({ w, manage = false, strip = false }: Props & { manage?: boolean; strip?: boolean }) {
  const { zh, t, label } = useLabels();
  const [query, search] = useState(""),
    [folder, setFolder] = useState(""),
    [star, favorites] = useState(false);
  const items = [...w.items.values()].sort(
    (a, b) => Number(b.favorite) - Number(a.favorite) || a.name.localeCompare(b.name),
  );
  const filtered = items.filter(
    (i) =>
      (!folder || folder === i.folder) &&
      (!star || i.favorite) &&
      (label(i.name) + " " + label(i.folder)).toLowerCase().includes(query.toLowerCase()),
  );
  return (
    <>
      {!strip && (
        <div className="ta-row">
          <input
            placeholder={t("搜索资产", "Search assets")}
            value={query}
            onChange={(e) => search(e.target.value)}
          />
          <select
            aria-label={t("文件夹", "Folder")}
            value={folder}
            onChange={(e) => setFolder(e.target.value)}
          >
            <option value="">{t("全部文件夹", "All folders")}</option>
            {[...new Set(items.map((i) => i.folder))].map((f) => (
              <option key={f} value={f}>
                {label(f)}
              </option>
            ))}
          </select>
          <button title={t("收藏", "Favorites")} aria-pressed={star} onClick={() => favorites(!star)}>
            <Star size={14} />
          </button>
        </div>
      )}
      <div className="ta-grid">
        {filtered.map((item) => (
          <Tile key={item.id} {...{ item, w, manage }} />
        ))}
      </div>
    </>
  );
}
function Actions({ w }: Props) {
  const { zh, t, label } = useLabels();
  const i = w.current;
  return (
    <div className="ta-row">
      {w.instances.length > 0 && (
        <button
          aria-pressed={w.boxing}
          title={t(
            "从左向右全选框内，反向交叉选择。Shift 加选",
            "Drag right to contain, left to cross. Shift adds",
          )}
          onClick={() => {
            w.moving = w.copying = false;
            w.armed = "";
            w.boxing = !w.boxing;
            w.notify();
          }}
        >
          {t("框选", "Box select")}
        </button>
      )}
      {w.instances.length > 0 && <button onClick={() => w.fit?.()}>{t("聚焦", "Fit")}</button>}
      <button
        title={t("撤销资产操作", "Undo asset edit")}
        disabled={!w.past.length}
        onClick={() => w.history(false)}
      >
        <Undo2 size={14} />
      </button>
      <button
        title={t("重做资产操作", "Redo asset edit")}
        disabled={!w.future.length}
        onClick={() => w.history(true)}
      >
        <Redo2 size={14} />
      </button>
      {i && (
        <>
          {w.selection.size > 1 && (
            <strong>
              {t("已选", "Selected")} · {w.selection.size}
            </strong>
          )}
          <button onClick={() => w.edit({ layer: w.activeLayer })}>
            {t("移至当前层", "To active layer")}
          </button>
          <button aria-pressed={w.moving && !w.copying} onClick={() => w.command("move")}>
            {t("移动 M", "Move M")}
          </button>
          <button aria-pressed={w.copying} onClick={() => w.command("copy")}>
            {t("复制", "Copy")}
          </button>
          <button onClick={() => w.command("rotate")}>{t("旋转 15°", "Rotate 15°")}</button>
          <input
            type="color"
            title={t("所选颜色", "Selection color")}
            value={i.color ?? "#cccccc"}
            onChange={(e) => w.edit({ color: e.target.value, finish: undefined })}
          />
          {(i.color || i.finish) && (
            <button onClick={() => w.edit({ color: undefined, finish: undefined })}>
              {t("原材质", "Original finish")}
            </button>
          )}
          <button onClick={() => open(w)}>{t("替换 / 编辑", "Replace / Edit")}</button>
          <button onClick={() => w.command("delete")}>{t("删除", "Delete")}</button>
        </>
      )}
      {(w.armed || w.moving) && <span>{t("点击落点 · Esc 取消", "Click to place · Esc to cancel")}</span>}
    </div>
  );
}
function acceptAssets(w: Workspace): React.HTMLAttributes<HTMLElement> {
  return {
    onDragOver(e) {
      if (e.dataTransfer.types.includes("Files")) {
        e.preventDefault();
        e.dataTransfer.dropEffect = w.importing ? "none" : "copy";
      }
    },
    onDrop(e) {
      if (!e.dataTransfer.files.length) return;
      e.preventDefault();
      e.stopPropagation();
      if (!w.importing) void w.importFiles(Array.from(e.dataTransfer.files));
    },
  };
}
export function AssetShelf({ zh, ...props }: Props & { zh: boolean; strip?: boolean }) {
  return (
    <AssetZh.Provider value={zh}>
      <Shelf {...props} />
    </AssetZh.Provider>
  );
}
function Shelf({ w, strip = false }: Props & { strip?: boolean }) {
  const { zh, t, label } = useLabels();
  useWorkspace(w);
  const show = !strip || w.strip;
  useEffect(() => {
    if (show) w.start();
  }, [w, show]);
  if (!show) return null;
  return (
    <section {...acceptAssets(w)} className={"ta " + (strip ? "ta-strip" : "ta-side")}>
      <button title={t("打开资产库", "Open asset library")} onClick={() => open(w)}>
        <FolderOpen size={16} />
        TOMO Asset
      </button>
      <select
        aria-label={t("放置方式", "Placement")}
        value={w.mounting}
        onChange={(e) => {
          w.mounting = e.target.value as typeof w.mounting;
          w.notify();
        }}
      >
        <option value="workplane">{t("工作平面", "Workplane")}</option>
        <option value="upright">{t("保持竖直", "Keep upright")}</option>
        <option value="surface">{t("贴合表面", "Align to face")}</option>
      </select>
      <Grid w={w} strip={strip} />
      <Actions w={w} />
      {w.importing && (
        <small role="status">
          {t("正在导入", "Importing")} {w.importing}
        </small>
      )}
      {w.message && <small>{assetMessage(w.message, zh)}</small>}
    </section>
  );
}
function Numeric({
  name,
  value,
  apply,
  min,
}: {
  name: string;
  value: number;
  apply: (n: number) => void;
  min?: number;
}) {
  return (
    <label>
      {name}
      <input
        type="number"
        step="any"
        min={min}
        key={value}
        defaultValue={Number(value.toFixed(3))}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
        }}
        onBlur={(e) => {
          if (e.target.value && e.target.validity.valid) apply(e.target.valueAsNumber);
          else e.target.value = String(value);
        }}
      />
    </label>
  );
}
function LinearArray({ w }: Props) {
  const { zh, t, label } = useLabels();
  return (
    <form
      className="ta-row"
      onSubmit={(e) => {
        e.preventDefault();
        const data = new FormData(e.currentTarget);
        const spacing = Number(data.get("spacing"));
        if (!spacing) return;
        w.line(Number(data.get("count")), spacing / 1000 / w.unit);
        w.manager = false;
        w.cancel();
        w.fit?.();
      }}
    >
      <label>
        {t("总件数", "Total count")}
        <input style={{ width: 62 }} type="number" name="count" required min={2} defaultValue={5} />
      </label>
      <label>
        {t("X 间距 mm", "X spacing mm")}
        <input
          style={{ width: 80 }}
          type="number"
          name="spacing"
          required
          step="any"
          defaultValue={1200}
          onInput={(e) =>
            e.currentTarget.setCustomValidity(
              e.currentTarget.valueAsNumber === 0 ? t("间距不能为零", "Spacing cannot be zero") : "",
            )
          }
        />
      </label>
      <button
        title={t("沿所选资产的局部 X 轴排列，包含原件", "Along the local X axis, including the original")}
      >
        {t("等距排列", "Linear array")}
      </button>
    </form>
  );
}
function Details({ w, item, selection }: Props & { item: Item; selection: ScatterSelection }) {
  const { zh, t, label } = useLabels();
  const m = w.models.get(item.id),
    a = w.mount,
    i = w.current;
  useEffect(() => {
    void w.load(item.id);
  }, [item.id, w]);
  const [pending, confirmSwap] = useState<boolean>();
  const ask = (all: boolean) => (w.losesZones(all) ? confirmSwap(all) : w.swap(all));
  function mount(p: Partial<typeof a>) {
    w.mounts.set(item.id, { ...a, ...p });
    w.notify();
  }
  function save(p: Partial<Item>) {
    void w.save({ ...item, ...p }).catch(w.fail);
  }
  return (
    <aside>
      <div className="ta-row">
        <strong>{label(item.name)}</strong>
        <button
          title={t("加入收藏", "Toggle favorite")}
          aria-pressed={item.favorite}
          onClick={() => save({ favorite: !item.favorite })}
        >
          <Star size={16} fill={item.favorite ? "currentColor" : "none"} />
        </button>
      </div>
      <LibraryEntry w={w} item={item} />
      <label>
        {t("文件夹", "Folder")}
        <input
          defaultValue={label(item.folder)}
          onBlur={(e) => {
            if (e.target.value.trim() && label(item.folder) !== e.target.value.trim())
              save({ folder: e.target.value.trim() });
          }}
        />
      </label>
      {m && (
        <>
          <img src={m.thumb} alt={label(item.name)} />
          {m.stepParts && (
            <span>
              STEP · {m.stepParts} {t("个零件 · 整件放置", "parts · Place as one")}
            </span>
          )}
          <b>{m.dimensions.map((n) => Math.round(1000 * n * a.size)).join(" × ")} mm</b>
          <div className="ta-row">
            {m.dimensions[2] > 0 && (
              <Numeric
                name={t("高度 mm", "Height mm")}
                value={1000 * m.dimensions[2] * a.size}
                min={0.001}
                apply={(n) => mount({ size: n / (1000 * m.dimensions[2]) })}
              />
            )}
            <Numeric name={t("朝向 °", "Heading °")} value={a.turn} apply={(turn) => mount({ turn })} />
          </div>
          <span>{t("基点相对底面中心 · mm", "Offset from bottom center · mm")}</span>
          <div className="ta-row">
            {a.base.map((v, k) => (
              <Numeric
                key={k}
                name={"XYZ"[k]}
                value={v * a.size * 1000}
                apply={(n) => {
                  const base: Point = [...a.base];
                  base[k] = n / (1000 * a.size);
                  mount({ base });
                }}
              />
            ))}
          </div>
          <div className="ta-row">
            <button onClick={() => mount(defaultMount(item.id))}>{t("重置", "Reset")}</button>
            <button className="ta-primary" onClick={() => arm(w, item.id)}>
              {w.mounting === "workplane"
                ? t("放到工作平面", "Place on workplane")
                : w.mounting === "surface"
                  ? t("贴合表面", "Align to face")
                  : t("保持竖直", "Keep upright")}
            </button>
          </div>
          <ScatterPanel w={w} selection={selection} />
          {i && (
            <>
              <hr />
              <strong>
                {t("已选", "Selected")} · {label(w.items.get(i.id)?.name ?? "")}
              </strong>
              {w.selection.size > 1 ? (
                <Numeric
                  key={w.editNumber}
                  name={t("整组旋转 °", "Rotate group °")}
                  value={0}
                  apply={(degrees) => w.rotate(degrees)}
                />
              ) : (
                <>
                  <FinishEditor key={i.key} w={w} instance={i.key} zh={zh} />
                  <div className="ta-row">
                    <Numeric
                      name={t("旋转 °", "Rotation °")}
                      value={i.angle}
                      apply={(angle) => w.edit({ angle })}
                    />
                    <Numeric
                      name={t("缩放", "Scale")}
                      min={0.001}
                      value={i.scale}
                      apply={(scale) => w.edit({ scale })}
                    />
                  </div>
                  {i.stretch && (
                    <button onClick={() => w.edit({ stretch: undefined })}>
                      {t("重置轴向缩放", "Reset axis scale")}
                    </button>
                  )}
                  <LinearArray w={w} />
                </>
              )}
              {pending !== undefined && (
                <div className="ta-notice" role="alert">
                  {t(
                    "更换款式将清除分区覆盖，保留整件材质。",
                    "Replacing clears zone overrides but keeps the overall finish.",
                  )}
                  <div className="ta-row">
                    <button onClick={() => confirmSwap(undefined)}>{t("取消", "Cancel")}</button>
                    <button className="ta-primary" onClick={() => w.swap(pending)}>
                      {pending
                        ? t("确认替换同款", "Replace family now")
                        : t("确认替换选中", "Replace selected now")}
                    </button>
                  </div>
                </div>
              )}
              <div className="ta-row">
                {w.selection.size === 1 && (
                  <button
                    disabled={i.family !== i.id}
                    onClick={() => w.edit({ family: crypto.randomUUID() })}
                  >
                    {t("设为独立", "Make unique")}
                  </button>
                )}
                <button onClick={() => ask(false)}>{t("替换选中", "Replace selected")}</button>
                {w.selection.size === 1 && (
                  <button onClick={() => ask(true)}>
                    {t("替换同款", "Replace family")} (
                    {w.instances.filter((j) => j.family === i.family).length})
                  </button>
                )}
              </div>
            </>
          )}
        </>
      )}
    </aside>
  );
}
function Capture({ w, capture }: Props & { capture: (name: string) => Promise<File> }) {
  const { zh, t, label } = useLabels();
  const [name, setName] = useState<string>();
  if (name === undefined)
    return (
      <button disabled={!!w.importing} onClick={() => setName("")}>
        {t("从选中对象创建", "Create from selection")}
      </button>
    );
  return (
    <form
      className="ta-row"
      onSubmit={async (e) => {
        e.preventDefault();
        if (!name.trim() || w.importing) return;
        w.importing = name;
        w.message = "";
        w.notify();
        try {
          await w.import(await capture(name.trim()));
          setName(undefined);
        } catch (err) {
          w.fail(err);
        } finally {
          w.importing = "";
          w.notify();
        }
      }}
    >
      <input
        aria-label={t("资产名称", "Asset name")}
        placeholder={t("资产名称", "Asset name")}
        value={name}
        onChange={(e) => setName(e.target.value)}
        autoFocus
      />
      <button type="submit" disabled={!name.trim() || !!w.importing}>
        {t("保存为资产", "Save as asset")}
      </button>
      <button type="button" onClick={() => setName(undefined)}>
        {t("取消", "Cancel")}
      </button>
    </form>
  );
}
export function AssetDialog({
  zh,
  ...props
}: Props & { zh: boolean; selection: ScatterSelection; capture: (name: string) => Promise<File> }) {
  return (
    <AssetZh.Provider value={zh}>
      <Dialog {...props} />
    </AssetZh.Provider>
  );
}
function Dialog({
  w,
  capture,
  selection,
}: Props & { selection: ScatterSelection; capture: (name: string) => Promise<File> }) {
  const { zh, t, label } = useLabels();
  useWorkspace(w);
  const input = useRef<HTMLInputElement>(null);
  if (!w.manager) return null;
  const item = w.items.get(w.focus) ?? w.items.values().next().value;
  if (item && !w.focus) w.focus = item.id;
  const close = () => {
    w.manager = false;
    w.notify();
  };
  return createPortal(
    <div
      className="ta ta-overlay"
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") close();
      }}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <section role="dialog" aria-label="TOMO Asset" aria-modal="true" {...acceptAssets(w)}>
        <header>
          <Boxes /> <strong>TOMO Asset</strong>
          <span>
            {t("本机与项目", "Local & project")} · {w.items.size}
          </span>
          <Capture w={w} capture={capture} />
          <input
            ref={input}
            type="file"
            hidden
            multiple
            accept=".glb,.step,.stp,.skp"
            onChange={async (e) => {
              const files = Array.from(e.target.files ?? []);
              e.target.value = "";
              await w.importFiles(files);
            }}
          />
          <button className="ta-primary" disabled={!!w.importing} onClick={() => input.current?.click()}>
            <Plus size={15} />
            {t("导入 GLB / STEP / SKP", "Import GLB / STEP / SKP")}
          </button>
          <button title={t("关闭", "Close")} onClick={close}>
            <X size={16} />
          </button>
        </header>
        <main>
          <article>
            <small role="status">
              {w.importing
                ? t("正在导入", "Importing") + " " + w.importing
                : t(
                    "拖入 GLB、STEP、STP 或 SKP 文件 · 在本机转换，保留原文件",
                    "Drop GLB, STEP, STP or SKP files here. Files are converted locally. Originals are kept.",
                  )}
            </small>
            <Grid w={w} manage />
            {w.message && <p role="alert">{assetMessage(w.message, zh)}</p>}
          </article>
          {item && <Details key={item.id + w.selected} w={w} item={item} selection={selection} />}
        </main>
      </section>
    </div>,
    document.body,
  );
}
