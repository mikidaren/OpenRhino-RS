import { ARCH_MATERIALS } from "../rhino/arch";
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
  w.armed = w.focus = id;
  w.manager = false;
  w.notify();
}
function Tile({ item, w, manage }: { item: Item; w: Workspace; manage: boolean }) {
  const { id, name } = item;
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
      (i.name + " " + i.folder).toLowerCase().includes(query.toLowerCase()),
  );
  return (
    <>
      {!strip && (
        <div className="ta-row">
          <input placeholder="搜索资产" value={query} onChange={(e) => search(e.target.value)} />
          <select aria-label="文件夹" value={folder} onChange={(e) => setFolder(e.target.value)}>
            <option value="">全部文件夹</option>
            {[...new Set(items.map((i) => i.folder))].map((f) => (
              <option key={f}>{f}</option>
            ))}
          </select>
          <button title="收藏" aria-pressed={star} onClick={() => favorites(!star)}>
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
  const i = w.current;
  return (
    <div className="ta-row">
      {w.instances.length > 0 && <button onClick={() => w.fit?.()}>聚焦</button>}
      <button title="撤销资产操作" disabled={!w.past.length} onClick={() => w.history(false)}>
        <Undo2 size={14} />
      </button>
      <button title="重做资产操作" disabled={!w.future.length} onClick={() => w.history(true)}>
        <Redo2 size={14} />
      </button>
      {i && (
        <>
          <button aria-pressed={w.moving && !w.copying} onClick={() => w.command("move")}>
            移动 M
          </button>
          <button aria-pressed={w.copying} onClick={() => w.command("copy")}>
            复制
          </button>
          <button onClick={() => w.command("rotate")}>旋转 15°</button>
          <input
            type="color"
            title="单件颜色"
            value={i.color ?? "#cccccc"}
            onChange={(e) => w.edit({ color: e.target.value, finish: undefined })}
          />
          {(i.color || i.finish) && (
            <button onClick={() => w.edit({ color: undefined, finish: undefined })}>原材质</button>
          )}
          <button onClick={() => open(w)}>替换 / 编辑</button>
          <button onClick={() => w.command("delete")}>删除</button>
        </>
      )}
      {(w.armed || w.moving) && <span>点击落点 · Esc 取消</span>}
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
export function AssetShelf({ w, strip = false }: Props & { strip?: boolean }) {
  useWorkspace(w);
  const show = !strip || w.strip;
  useEffect(() => {
    if (show) w.start();
  }, [w, show]);
  if (!show) return null;
  return (
    <section {...acceptAssets(w)} className={"ta " + (strip ? "ta-strip" : "ta-side")}>
      <button title="打开资产库" onClick={() => open(w)}>
        <FolderOpen size={16} />
        TOMO Asset
      </button>
      <Grid w={w} strip={strip} />
      <Actions w={w} />
      {w.importing && <small role="status">正在导入 {w.importing}</small>}
      {w.message && <small>{w.message}</small>}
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
        总件数
        <input style={{ width: 62 }} type="number" name="count" required min={2} defaultValue={5} />
      </label>
      <label>
        X 间距 mm
        <input
          style={{ width: 80 }}
          type="number"
          name="spacing"
          required
          step="any"
          defaultValue={1200}
          onInput={(e) =>
            e.currentTarget.setCustomValidity(e.currentTarget.valueAsNumber === 0 ? "间距不能为零" : "")
          }
        />
      </label>
      <button title="沿所选资产的局部 X 轴排列，包含原件">等距排列</button>
    </form>
  );
}
function Details({ w, item }: Props & { item: Item }) {
  const m = w.models.get(item.id),
    a = w.mount,
    i = w.current;
  useEffect(() => {
    void w.load(item.id);
  }, [item.id, w]);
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
        <strong>{item.name}</strong>
        <button title="加入收藏" aria-pressed={item.favorite} onClick={() => save({ favorite: !item.favorite })}>
          <Star size={16} fill={item.favorite ? "currentColor" : "none"} />
        </button>
      </div>
      <label>
        文件夹
        <input
          defaultValue={item.folder}
          onBlur={(e) => {
            if (e.target.value.trim() && item.folder !== e.target.value.trim())
              save({ folder: e.target.value.trim() });
          }}
        />
      </label>
      {m && (
        <>
          <img src={m.thumb} alt={item.name} />
          {m.stepParts && <span>STEP · {m.stepParts} 个零件 · 整件放置</span>}
          <b>{m.dimensions.map((n) => Math.round(1000 * n * a.size)).join(" × ")} mm</b>
          <div className="ta-row">
            {m.dimensions[2] > 0 && (
              <Numeric
                name="高度 mm"
                value={1000 * m.dimensions[2] * a.size}
                min={0.001}
                apply={(n) => mount({ size: n / (1000 * m.dimensions[2]) })}
              />
            )}
            <Numeric name="朝向 °" value={a.turn} apply={(turn) => mount({ turn })} />
          </div>
          <span>基点相对底面中心 · mm</span>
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
            <button onClick={() => mount(defaultMount())}>重置</button>
            <button className="ta-primary" onClick={() => arm(w, item.id)}>
              放到工作平面
            </button>
          </div>
          {i && (
            <>
              <hr />
              <strong>已选 · {w.items.get(i.id)?.name}</strong>
              <select
                aria-label="单件材质"
                value={i.finish ?? ""}
                onChange={(e) => w.edit({ color: undefined, finish: e.target.value || undefined })}
              >
                <option value="">原材质</option>
                {ARCH_MATERIALS.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.nameZh}
                  </option>
                ))}
              </select>
              <div className="ta-row">
                <Numeric name="旋转 °" value={i.angle} apply={(angle) => w.edit({ angle })} />
                <Numeric name="缩放" min={0.001} value={i.scale} apply={(scale) => w.edit({ scale })} />
              </div>
              {i.stretch && <button onClick={() => w.edit({ stretch: undefined })}>重置轴向缩放</button>}
              <LinearArray w={w} />
              <div className="ta-row">
                <button disabled={i.family !== i.id} onClick={() => w.edit({ family: crypto.randomUUID() })}>
                  设为独立
                </button>
                <button onClick={() => w.swap(false)}>替换选中</button>
                <button onClick={() => w.swap(true)}>
                  替换同款 ({w.instances.filter((j) => j.family === i.family).length})
                </button>
              </div>
            </>
          )}
        </>
      )}
    </aside>
  );
}
function Capture({ w, capture }: Props & { capture: (name: string) => Promise<File> }) {
  const [name, setName] = useState<string>();
  if (name === undefined)
    return (
      <button disabled={!!w.importing} onClick={() => setName("")}>
        从选中对象创建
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
        aria-label="资产名称"
        placeholder="资产名称"
        value={name}
        onChange={(e) => setName(e.target.value)}
        autoFocus
      />
      <button type="submit" disabled={!name.trim() || !!w.importing}>
        保存为资产
      </button>
      <button type="button" onClick={() => setName(undefined)}>
        取消
      </button>
    </form>
  );
}
export function AssetDialog({ w, capture }: Props & { capture: (name: string) => Promise<File> }) {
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
          <span>本机与项目 · {w.items.size}</span>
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
            导入 GLB / STEP / SKP
          </button>
          <button title="关闭" onClick={close}>
            <X size={16} />
          </button>
        </header>
        <main>
          <article>
            <small role="status">
              {w.importing
                ? "正在导入 " + w.importing
                : "拖入 GLB、STEP、STP 或 SKP 文件 · 在本机转换，保留原文件"}
            </small>
            <Grid w={w} manage />
            {w.message && <p role="alert">{w.message}</p>}
          </article>
          {item && <Details key={item.id} w={w} item={item} />}
        </main>
      </section>
    </div>,
    document.body,
  );
}
