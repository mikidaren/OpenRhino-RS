import { useState, useEffect, useRef, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { Plus, RefreshCw, Trash2, Copy, Play, Pause, List, LayoutGrid, Undo2, Redo2, Camera } from "lucide-react";
import type { Scenes } from "./useScenes";
import type { Tomo3DNamedView as View } from "../core/projectIO";
import { keys, labels, enabled } from "./model";
import "./scenes.css";

function shortcuts(api: Scenes, e: KeyboardEvent) {
  e.stopPropagation();
  if ((e.metaKey || e.ctrlKey) && /^[zy]$/i.test(e.key) && !(e.target instanceof HTMLInputElement)) {
    e.preventDefault();
    api.undo(e.shiftKey || e.key.toLowerCase() === "y");
  }
}
function drag(a: Scenes, v: View) {
  return {
    draggable: true,
    onDragStart: (e: React.DragEvent) => e.dataTransfer.setData("application/x-tomo-scene", v.id),
    onDragOver: (e: React.DragEvent) => {
      if (e.dataTransfer.types.includes("application/x-tomo-scene")) e.preventDefault();
    },
    onDrop: (e: React.DragEvent) => {
      const source = a.views.find((x) => x.id === e.dataTransfer.getData("application/x-tomo-scene"));
      if (source && source !== v) a.move(source, a.views.indexOf(v));
    },
  };
}
function Playback({ a }: { a: Scenes }) {
  const title = a.playing ? (a.zh ? "暂停" : "Pause") : a.zh ? "播放漫游" : "Play scenes";
  return (
    <button
      title={title}
      aria-label={title}
      disabled={!a.views.some((v) => !v.scene?.excluded)}
      onClick={a.toggle}
    >
      {a.playing ? <Pause /> : <Play />}
    </button>
  );
}
export function SceneTabs({ api: a }: { api: Scenes }) {
  const [popup, show] = useState<{ v: View; x: number; y: number }>();
  const [rename, setRename] = useState("");
  const t = (cn: string, en: string) => (a.zh ? cn : en);
  const strip = useRef<HTMLDivElement>(null);
  useEffect(() => {
    strip.current?.querySelector('[aria-current="true"]')?.scrollIntoView({ inline: "nearest", block: "nearest" });
  }, [a.current?.id]);
  useEffect(() => {
    if (!popup) return;
    function close() {
      show(undefined);
    }
    window.addEventListener("pointerdown", close);
    window.addEventListener("blur", close);
    return () => {
      window.removeEventListener("pointerdown", close);
      window.removeEventListener("blur", close);
    };
  }, [popup]);
  function manage(settings: boolean) {
    a.open();
    requestAnimationFrame(() => {
      const el = document.querySelector<HTMLDetailsElement>(".ts-settings");
      if (el && settings) el.open = true;
      el?.scrollIntoView({ block: "nearest" });
    });
  }
  const v = popup?.v;
  const actions: [string, () => void][] = v
    ? [
        [t("添加场景", "Add scene"), () => a.save(undefined, false)],
        [t("更新场景", "Update scene"), () => a.save(undefined, false, v)],
        [t("重命名", "Rename"), () => setRename(v.id)],
        [t("复制", "Duplicate"), () => a.duplicate(v)],
        [t("删除", "Delete"), () => a.remove(v.id)],
        [t("左移", "Move left"), () => a.move(v, a.views.indexOf(v) - 1)],
        [t("右移", "Move right"), () => a.move(v, a.views.indexOf(v) + 1)],
        [
          (v.scene?.excluded ? "" : "✓ ") + t("参与漫游", "Include in animation"),
          () => a.patch(v, { excluded: !v.scene?.excluded }),
        ],
        [
          a.playing ? t("暂停", "Pause") : t("从此处播放", "Play from here"),
          () => (a.playing ? a.toggle() : a.visit(v, !v.scene?.excluded)),
        ],
        [t("场景管理", "Manage scenes"), () => manage(false)],
        [t("过渡设置", "Transitions"), () => manage(true)],
      ]
    : [];
  return (
    <nav
      className="ts-tabs"
      onKeyDown={(e) => {
        shortcuts(a, e);
        if (e.key === "Escape") show(undefined);
      }}
      aria-label={t("场景横栏", "Scene tabs")}
    >
      <Playback a={a} />
      <div ref={strip}>
        {a.views.map((v) =>
          rename === v.id ? (
            <input
              autoFocus
              key={v.id}
              defaultValue={v.name}
              onFocus={(e) => e.target.select()}
              onBlur={(e) => {
                if (e.target.value.trim()) a.patch(v, {}, e.target.value.trim());
                setRename("");
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") e.currentTarget.blur();
                if (e.key === "Escape") {
                  e.currentTarget.value = v.name;
                  setRename("");
                }
              }}
            />
          ) : (
            <button
              key={v.id}
              {...drag(a, v)}
              aria-current={a.current === v}
              title={v.scene?.description || v.name}
              onClick={() => a.visit(v)}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                show({
                  v,
                  x: Math.min(e.clientX, innerWidth - 200),
                  y: Math.max(0, Math.min(e.clientY, innerHeight - 350)),
                });
              }}
            >
              {v.name}
            </button>
          ),
        )}
      </div>
      <button title={t("添加场景", "Add scene")} onClick={() => a.save(undefined, false)}>
        <Plus />
      </button>
      {popup &&
        createPortal(
          <div
            className="ts-menu"
            role="menu"
            style={{ left: popup.x, top: popup.y }}
            onPointerDown={(e) => e.stopPropagation()}
          >
            {actions.map(([name, action]) => (
              <button
                key={name}
                role="menuitem"
                onClick={() => {
                  show(undefined);
                  action();
                }}
              >
                {name}
              </button>
            ))}
          </div>,
          document.body,
        )}
    </nav>
  );
}

export function ScenePanel({ api: a }: { api: Scenes }) {
  const { current: v, prefs: p, views, zh } = a;
  const t = (cn: string, en: string) => (zh ? cn : en);
  const groups = new Map<string, View[]>();
  for (const x of views) {
    const name = x.scene?.folder ?? "";
    if (!groups.has(name)) groups.set(name, []);
    groups.get(name)!.push(x);
  }
  const mask = v ? keys.filter((k) => enabled(v, k)) : p.mask;
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    host.current?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "nearest" });
  }, [v?.id]);
  return (
    <div className="ts-panel" ref={host} onKeyDown={(e) => shortcuts(a, e)}>
      <div className="ts-tools">
        <button title={t("添加场景", "Add scene")} onClick={() => a.save()}>
          <Plus />
          {t("添加", "Add")}
        </button>
        <button
          title={t("更新场景", "Update scene")}
          disabled={!v}
          onClick={() => a.save(undefined, undefined, v)}
        >
          <RefreshCw />
          {t("更新", "Update")}
        </button>
        <button title={t("复制", "Duplicate")} disabled={!v} onClick={() => a.duplicate(v!)}>
          <Copy />
        </button>
        <button title={t("删除场景", "Delete scene")} disabled={!v} onClick={() => a.remove(v!.id)}>
          <Trash2 />
        </button>
        <button title={t("撤销场景编辑", "Undo scene edit")} disabled={!a.canUndo} onClick={() => a.undo()}>
          <Undo2 />
        </button>
        <button title={t("重做场景编辑", "Redo scene edit")} disabled={!a.canRedo} onClick={() => a.undo(true)}>
          <Redo2 />
        </button>
        <Playback a={a} />
        <button
          title={p.cards ? t("列表", "List") : t("缩略图", "Thumbnails")}
          onClick={() => a.prefer({ cards: !p.cards })}
        >
          {p.cards ? <List /> : <LayoutGrid />}
        </button>
      </div>
      {!views.length && (
        <p>{t("调整视角后，点击「添加」保存第一个场景。", "Frame your view and click Add to save a scene.")}</p>
      )}
      <div className="ts-views">
        {[...groups].map(([group, list]) => (
          <div key={group}>
            {group && <strong>{group}</strong>}
            <div className={p.cards ? "ts-cards" : "ts-list"}>
              {list.map((x) => (
                <button
                  key={x.id}
                  aria-current={x === v}
                  onClick={() => a.visit(x)}
                  title={x.scene?.description || x.name}
                  {...drag(a, x)}
                >
                  {p.cards &&
                    (x.scene?.thumbnail ? (
                      <img src={x.scene.thumbnail} draggable={false} />
                    ) : (
                      <span>
                        <Camera />
                      </span>
                    ))}
                  <b>{x.name}</b>
                </button>
              ))}
            </div>
          </div>
        ))}
      </div>
      {v && (
        <div className="ts-fields" key={v.id}>
          {(["name", "folder", "description"] as const).map((key, i) => {
            const value = (key === "name" ? v.name : v.scene?.[key]) ?? "";
            return (
              <label key={key + value}>
                {[t("名称", "Name"), t("文件夹", "Folder"), t("说明", "Description")][i]}
                <input
                  defaultValue={value}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") e.currentTarget.blur();
                    if (e.key === "Escape") {
                      e.currentTarget.value = value;
                      e.currentTarget.blur();
                    }
                  }}
                  onBlur={(e) => {
                    const next = e.target.value.trim();
                    if (next === value) return;
                    if (key === "name") {
                      if (next) a.patch(v, {}, next);
                      else e.target.value = value;
                    } else a.patch(v, { [key]: next });
                  }}
                />
              </label>
            );
          })}
          <label>
            <input
              type="checkbox"
              checked={!v.scene?.excluded}
              onChange={() => a.patch(v, { excluded: !v.scene?.excluded })}
            />
            {t("参与漫游", "Include in animation")}
          </label>
        </div>
      )}
      <details open>
        <summary>{t("保存的属性", "Properties to save")}</summary>
        <div className="ts-mask">
          {keys.map((k) => (
            <label key={k}>
              <input type="checkbox" checked={mask.includes(k)} onChange={() => a.mask(k)} />
              {labels[k][zh ? 0 : 1]}
            </label>
          ))}
        </div>
      </details>
      <details className="ts-settings">
        <summary>{t("过渡设置", "Transitions")}</summary>
        <label>
          <input type="checkbox" checked={p.motion} onChange={() => a.prefer({ motion: !p.motion })} />
          {t("启用过渡", "Enable transitions")}
        </label>
        <label>
          <input type="checkbox" checked={p.loop} onChange={() => a.prefer({ loop: !p.loop })} />
          {t("循环播放", "Loop")}
        </label>
        {(["duration", "dwell"] as const).map((k) => (
          <label key={k}>
            {k === "duration" ? t("过渡", "Transition") : t("停留", "Delay")}
            <input
              type="range"
              min={0}
              max={k === "duration" ? 5 : 10}
              step={0.1}
              value={p[k]}
              onChange={(e) => a.prefer({ [k]: Number(e.target.value) })}
            />
            {p[k].toFixed(1)} s
          </label>
        ))}
      </details>
    </div>
  );
}
