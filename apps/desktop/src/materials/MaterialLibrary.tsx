import { Calibration } from "./TextureGauge";
import { useState, useSyncExternalStore, type ReactNode } from "react";
import { FolderPlus, Pencil, Trash2, Check, Settings2, Ruler } from "lucide-react";
import type { TrayObjectBrush as Brush } from "../app/sketchUpMaterial";
import { FinishDetail } from "./FinishDetail";
import {
  catalog,
  categories,
  filter,
  members,
  swatches,
  toggleMember,
  type Group,
  type Item,
} from "./library";
import { TextureShelf } from "./TextureShelf";
import { textureLibrary, type LibraryTexture } from "./textureLibrary";
import { placeFinish, librarySource, registerPbr, textureById } from "./textures";
import "./library.css";

function textureBrush(image: LibraryTexture): Brush {
  return {
    name: image.name,
    textureId: registerPbr(image),
    materialId: "default",
    color: "#ffffff",
    appearance: { metalness: 0, roughness: 0.65, opacity: 1 },
  };
}
const key = "tomo3d.finish.groups.v1";
const listeners = new Set<() => void>();
const subscribe = (cb: () => void) => {
  listeners.add(cb);
  return () => {
    listeners.delete(cb);
  };
};
let stored: Group[] | undefined;
const snapshot = (): Group[] => {
  if (stored) return stored;
  try {
    const raw = localStorage.getItem(key);
    const parsed: unknown = JSON.parse(raw ?? "[]");
    stored = Array.isArray(parsed) ? (parsed as Group[]) : [];
  } catch {
    stored = [];
  }
  return stored;
};
const empty: Group[] = [];
function write(groups: Group[]) {
  try { localStorage.setItem(key, JSON.stringify(groups)); } catch { /* storage unavailable or quota full */ }
  stored = groups;
  listeners.forEach((fn) => fn());
}
type Props = {
  zh: boolean;
  choose: (b: Brush) => void;
  apply?: (b: Brush) => void;
  disabled?: boolean;
  project?: Brush[];
  favorites?: Brush[];
  colors?: ReactNode;
  active?: Brush;
};
export function MaterialLibrary({
  zh,
  choose,
  apply,
  disabled,
  project = [],
  favorites,
  colors,
  active,
}: Props) {
  const tr = (cn: string, en: string) => (zh ? cn : en);
  const groups = useSyncExternalStore(subscribe, snapshot, () => empty);
  const [selected, select] = useState(colors ? "colors" : "surfaces");
  const [calibrating, calibrate] = useState(false);
  const [source, pickSource] = useState<string>();
  const gauge = calibrating && textureById(source);
  const activeSource =
    active?.textureId && (librarySource(active.textureId));
  const [query, search] = useState("");
  const [action, act] = useState<"add" | "rename" | "delete" | "edit">();
  const [name, draft] = useState("");
  const group = groups.find((x) => x.id === selected);
  const all = catalog(zh);
  const projectItems = swatches(project);
  const editing = group && action === "edit";
  const mode = group || !selected.startsWith("user-") ? selected : "surfaces";
  const list = editing
    ? [...new Map([...all, ...projectItems, ...members(group, all)].map((x) => [x.key, x])).values()]
    : group
      ? members(group, all)
      : mode === "project"
        ? projectItems
        : mode === "favorites"
          ? swatches(favorites ?? [])
          : mode === "surfaces"
            ? all.filter((x) => x.group !== "default")
            : mode === "poly"
              ? all.filter((x) => x.brush.textureId)
              : all.filter((x) => x.group === mode);
  const visible = filter(list, query);
  function open(id: string) {
    calibrate(false);
    select(id);
    act(undefined);
    search("");
  }
  function rename() {
    const title = name.trim();
    if (!title || groups.some((g) => g.name === title && (action === "add" || g !== group))) return;
    if (action === "add") {
      const id = "user-" + crypto.randomUUID();
      write([...groups, { id, name: title, items: [] }]);
      open(id);
      act("edit");
    } else if (group) {
      write(groups.map((x) => (x === group ? { ...x, name: title } : x)));
      act(undefined);
    }
  }
  function toggle(item: Item) {
    write(groups.map((x) => (x === group ? toggleMember(x, item) : x)));
  }
  const button = (label: string, icon: ReactNode, click: () => void) => (
    <button type="button" title={label} aria-label={label} onClick={click}>
      {icon}
    </button>
  );
  const ruler = (
    <button
      type="button"
      aria-pressed={calibrating}
      title={tr("贴图校尺", "Texture ruler")}
      aria-label={tr("贴图校尺", "Texture ruler")}
      onClick={() => {
        pickSource(active?.textureId);
        calibrate(!calibrating);
      }}
    >
      <Ruler />
    </button>
  );
  const panel =
    calibrating &&
    !editing &&
    (gauge ? (
      <Calibration
        key={source}
        tile={gauge}
        zh={zh}
        disabled={disabled}
        onUse={(placement) => {
          const base =
            list.find((item) => item.brush.textureId === source)?.brush ??
            (active?.textureId === source ? active : undefined);
          choose({
            name: zh ? gauge.zh : gauge.name,
            color: gauge.color,
            materialId: "default",
            appearance: { metalness: gauge.metalness, roughness: gauge.roughness, opacity: 1 },
            ...base,
            textureId: placeFinish(gauge.id, placement),
          });
          calibrate(false);
        }}
      />
    ) : (
      <small>{tr("请选择一张贴图进行校尺", "Choose a texture to measure")}</small>
    ));
  return (
    <div className="finish-library" onKeyDown={(e) => e.stopPropagation()}>
      <div className="fl-bar">
        <select aria-label={tr("材质分类", "Collection")} value={mode} onChange={(e) => open(e.target.value)}>
          {colors && <option value="colors">{tr("纯色", "Colors")}</option>}
          <option value="surfaces">{tr("建筑饰面", "Architectural finishes")}</option>
          <option value="local">{tr("本地贴图", "Local textures")}</option>
          <option value="poly">Poly Haven · {all.filter((x) => x.brush.textureId).length}</option>
          <option value="project">
            {tr("项目材质", "In project")} · {projectItems.length}
          </option>
          {favorites && <option value="favorites">{tr("收藏", "Favorites")}</option>}
          <optgroup label={tr("默认分组", "Categories")}>
            {categories.map(([id, cn, en]) => (
              <option key={id} value={id}>
                {tr(cn, en)}
              </option>
            ))}
          </optgroup>
          {groups.length > 0 && (
            <optgroup label={tr("我的分组", "My groups")}>
              {groups.map((g) => (
                <option value={g.id} key={g.id}>
                  {g.name} · {g.items.length}
                </option>
              ))}
            </optgroup>
          )}
        </select>
        {button(tr("新建分组", "New group"), <FolderPlus />, () => {
          draft("");
          act("add");
        })}
        {group && (
          <>
            {button(tr("管理成员", "Manage members"), <Settings2 />, () => act(editing ? undefined : "edit"))}
            {button(tr("重命名分组", "Rename group"), <Pencil />, () => {
              draft(group.name);
              act("rename");
            })}
            {button(tr("删除分组", "Delete group"), <Trash2 />, () => act("delete"))}
          </>
        )}
      </div>
      {(action === "add" || action === "rename") && (
        <div className="fl-bar">
          <input
            autoFocus
            value={name}
            placeholder={tr("分组名称", "Group name")}
            onChange={(e) => draft(e.target.value)}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Enter") {
                e.preventDefault();
                rename();
              }
              if (e.key === "Escape") act(undefined);
            }}
          />
          <button
            type="button"
            disabled={
              !name.trim() || groups.some((g) => g.name === name.trim() && (action === "add" || g !== group))
            }
            onClick={rename}
          >
            {tr("确定", "OK")}
          </button>
          <button type="button" onClick={() => act(undefined)}>
            {tr("取消", "Cancel")}
          </button>
        </div>
      )}
      {action === "delete" && group && (
        <div className="fl-bar">
          {tr("仅删除分组？", "Remove group only?")}
          <button
            type="button"
            onClick={() => {
              write(groups.filter((g) => g !== group));
              open("surfaces");
            }}
          >
            {tr("确认删除", "Remove")}
          </button>
          <button type="button" onClick={() => act(undefined)}>
            {tr("取消", "Cancel")}
          </button>
        </div>
      )}
      {editing && (
        <div className="fl-bar">
          {tr("勾选组内材质", "Select members")}
          <button
            type="button"
            onClick={() => {
              search("");
              act(undefined);
            }}
          >
            {tr("完成", "Done")}
          </button>
        </div>
      )}
      {mode === "local" ? (
        <TextureShelf
          library={textureLibrary}
          ruler={ruler}
          calibration={panel}
          zh={zh}
          active={activeSource}
          disabled={disabled}
          inUse={
            new Set(
              project.flatMap((b) =>
                b.textureId ? [librarySource(b.textureId)] : [],
              ),
            )
          }
          choose={(image) => (calibrating ? pickSource(registerPbr(image)) : choose(textureBrush(image)))}
          apply={!calibrating && apply ? (image) => apply(textureBrush(image)) : undefined}
        />
      ) : mode === "colors" ? (
        colors
      ) : (
        <>
          {!editing && activeSource && <FinishDetail id={activeSource} zh={zh} />}
          <div className="fl-bar">
            <input
              type="search"
              aria-label={tr("搜索材质", "Search materials")}
              placeholder={tr("搜索材质", "Search materials")}
              value={query}
              onChange={(e) => search(e.target.value)}
            />
            {!editing && list.some((item) => item.brush.textureId) && ruler}
            <span>{visible.length}</span>
          </div>
          {panel}
          <div className="fl-items">
            {visible.map((item) => {
              const b = item.brush,
                t = textureById(b.textureId);
              const checked = editing
                ? group.items.some((x) => x.key === item.key)
                : active?.name === b.name && active.color === b.color && active.textureId === b.textureId;
              return (
                <button
                  type="button"
                  key={item.key}
                  disabled={!editing && (calibrating ? !t : disabled)}
                  title={b.name}
                  aria-label={b.name}
                  aria-pressed={checked}
                  onClick={() => (editing ? toggle(item) : calibrating ? pickSource(t?.id) : choose(b))}
                  onDoubleClick={() => {
                    if (!editing && !calibrating) apply?.(b);
                  }}
                >
                  <span
                    style={{
                      backgroundColor: b.color,
                      backgroundImage: t
                        ? "url(" + t.url + ")"
                        : "linear-gradient(140deg,#fff4,transparent 44%,#0002)",
                    }}
                  >
                    {editing && <i>{checked && <Check />}</i>}
                  </span>
                  <b>{b.name}</b>
                </button>
              );
            })}
          </div>
          {!visible.length && (
            <small>
              {group && !query
                ? tr("点击管理成员添加材质", "Manage members to add finishes")
                : tr("暂无匹配材质", "No matching finishes")}
            </small>
          )}
        </>
      )}
    </div>
  );
}
