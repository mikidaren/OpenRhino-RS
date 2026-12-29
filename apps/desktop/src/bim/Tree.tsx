import { useMemo, useState, useEffect, useRef } from "react";
import {
  Eye,
  EyeOff,
  Focus,
  ChevronDown,
  ChevronRight,
  Scan,
} from "lucide-react";
import {
  buildIndex,
  categories,
  chinese,
  type Item,
  type Category,
} from "./index";
import { isolate, toggle, presets, metrics } from "./display";
import type { useBim } from "./useBim";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import "./tree.css";
import { Editor } from "./Editor";
import { LintPanel } from "./LintPanel";
import { SectionsPanel } from "./SectionsPanel";
import { cutHeight } from "./sections";
import { Compare } from "./ComparePanel";
import { levelName, type Scope } from "./compare";

export type BimProps = Omit<
  ReturnType<typeof useBim>,
  "comparison" | "sections" | "mount" | "editor" | "prepareIfc" | "reports"
> & {
  initialLint?:boolean;
  openSheets?:()=>void;
  reports?: ReturnType<typeof useBim>["reports"];
  editor?: ReturnType<typeof useBim>["editor"];
  sections?: ReturnType<typeof useBim>["sections"];
  comparison?: ReturnType<typeof useBim>["comparison"];
  focus: (item: Item) => void;
};
const pageSize = 40;
export function Tree({
  view,
  bim,
  selected,
  selectedIds,
  zh,
}: {
  view: KernelReadProjectionV2;
  bim: BimProps;
  selected?: string;
  selectedIds?: readonly string[];
  zh: boolean;
}) {
  const t = (en: string, cn: string) => (zh ? cn : en);
  const category = (c: Category) => (zh ? chinese[categories.indexOf(c)] : c);
  const level = (i: Item) =>
    i.floor.key ? i.floor.name : t("Unassigned", "未分配");
  const index = useMemo(() => buildIndex(view, bim.labels), [view, bim.labels]);
  const [showLint, check] = useState(!!bim.initialLint);
  const [showSchedule, switchTab] = useState(false);
  const [query, search] = useState("");
  const [closed, collapse] = useState(new Set<string>());
  const [pages, setPages] = useState(new Map<string, number>());
  const [detail, inspect] = useState("");
  const [folded, fold] = useState(new Set<string>());
  const current = index.items.get(detail || selected || "");
  const dims = useMemo(() => current && metrics(current), [current]);
  const active = useRef<HTMLButtonElement>(null);
  const term = query.trim().toLowerCase();
  const key = (i: Item) => JSON.stringify([i.floor.key, i.category]);
  function reveal(item: Item) {
    search("");
    collapse((s) => {
      const n = new Set(s);
      n.delete(item.floor.key);
      return n;
    });
    const list = index.levels
      .find((l) => l.key === item.floor.key)!
      .groups.get(item.category)!;
    setPages((p) =>
      new Map(p).set(key(item), Math.floor(list.indexOf(item) / pageSize)),
    );
  }
  const prevSelectedRef = useRef<string | undefined>(undefined);
  useEffect(() => {
    if (prevSelectedRef.current === selected) return;
    prevSelectedRef.current = selected;
    if (selected) {
      const item = index.items.get(selected);
      if (item) {
        inspect("");
        reveal(item);
      }
    } else {
      inspect("");
    }
  }, [selected, index]);
  useEffect(() => {
    if (!selected) return;
    const frame = requestAnimationFrame(() =>
      active.current?.scrollIntoView?.({ block: "nearest" }),
    );
    return () => cancelAnimationFrame(frame);
  }, [selected, current]);
  const all = useMemo(() => Array.from(index.items.values()), [index]);
  const groups = useMemo(
    () => categories.map((c) => all.filter((i) => i.category === c)),
    [all],
  );
  const only = (items: Item[], scope: Scope) => {
    bim.comparison?.limit(scope);
    bim.update(isolate(all, items));
  };
  const eye = (items: Item[], name: string, scope?: Scope) => {
    const off = items.every((i) => bim.hidden.has(i.objectId));
    const mixed = !off && items.some((i) => bim.hidden.has(i.objectId));
    const label = (off ? t("Show ", "显示 ") : t("Hide ", "隐藏 ")) + name;
    return (
      <button
        type="button"
        aria-label={label}
        title={label}
        className={mixed ? "partial" : ""}
        onClick={() => {
          if (scope) bim.comparison?.toggleScope(scope, off);
          bim.update(toggle(bim.hidden, items));
        }}
      >
        {off ? <EyeOff /> : <Eye />}
      </button>
    );
  };
  const solo = (
    items: Item[],
    name: string,
    scope: Scope = { ids: items.map((i) => i.id) },
  ) => {
    const label = t("Isolate ", "隔离 ") + name;
    return (
      <button
        type="button"
        title={label}
        aria-label={label}
        onClick={() => only(items, scope)}
      >
        <Scan />
      </button>
    );
  };
  const title = t("BIM Tree", "BIM 构件树");
  const [expanded, expand] = useState(true);
  const hint = t("Name, category or storey", "名称、类别或楼层");
  const row = (
    items: Item[],
    name: string,
    open: boolean,
    click: () => void,
    floor = false,
  ) => (
    <>
      <button
        type="button"
        className="bim-label"
        title={name}
        aria-expanded={open}
        onClick={click}
      >
        {open ? <ChevronDown /> : <ChevronRight />}
        <span>{name}</span>
      </button>
      <small>{items.length}</small>
      {eye(
        items,
        name,
        term
          ? undefined
          : {
              floor: levelName(items[0]),
              categories: floor ? undefined : [items[0].category],
            },
      )}
      {solo(
        items,
        name,
        term
          ? undefined
          : {
              floor: levelName(items[0]),
              categories: floor ? undefined : [items[0].category],
            },
      )}
    </>
  );
  if (!index.total) return null;
  return (
    <section className="bim-tree" aria-label={title}>
      <div className="bim-row">
        <button
          type="button"
          className="bim-label"
          aria-expanded={expanded}
          onClick={() => expand(!expanded)}
        >
          {expanded ? <ChevronDown /> : <ChevronRight />}
          {title}
        </button>
        <small>
          {all.reduce((n, i) => n + Number(!bim.hidden.has(i.objectId)), 0)} /{" "}
          {index.total}
        </small>
        {bim.openSheets && <button type="button" onClick={bim.openSheets}>{zh ? "图册" : "Sheets"}</button>}
      </div>
      {expanded && bim.editor && (
        <Editor
          view={view}
          editor={bim.editor}
          zh={zh}
          index={index}
          selected={
            current?.mapped || (detail && current && !current.cache)
              ? [current.id]
              : (selectedIds ?? (selected ? [selected] : []))
          }
          select={bim.sections?.select}
        />
      )}
      {expanded && bim.sections && (
        <SectionsPanel
          tool={bim.sections}
          levels={index.levels}
          zh={zh}
          show={showSchedule}
          switchTab={(v) => {
            switchTab(v);
            check(false);
          }}
          lint={showLint}
          openLint={() => {
            switchTab(false);
            check(true);
          }}
        />
      )}
      {expanded && showLint && (
        <LintPanel
          items={all}
          reports={bim.reports}
          zh={zh}
          restore={() => {
            bim.comparison?.limit({});
            bim.update(new Set());
          }}
          locate={(i, edit) => {
            only([i], { ids: [i.id] });
            if (i.mapped || !i.cache) inspect(i.id);
            else bim.focus(i);
            if (edit)
              requestAnimationFrame(() =>
                document
                  .querySelector<HTMLSelectElement>(".bim-edit fieldset select")
                  ?.focus(),
              );
          }}
        />
      )}
      {expanded && !showSchedule && !showLint && (
        <>
          <div className="bim-presets">
            <button
              type="button"
              onClick={() => {
                bim.comparison?.limit({});
                bim.update(new Set());
                search("");
              }}
            >
              {t("All", "全部")}
            </button>
            {Object.entries(presets).map(([k, c], i) => (
              <button
                type="button"
                key={k}
                onClick={() =>
                  only(
                    all.filter((item) => c.includes(item.category)),
                    { categories: c },
                  )
                }
              >
                {
                  [
                    t("Structure", "仅结构"),
                    t("Envelope", "仅围护"),
                    t("Circulation", "仅交通"),
                  ][i]
                }
              </button>
            ))}
          </div>
          {bim.comparison && <Compare tool={bim.comparison} zh={zh} />}
          <input
            type="search"
            placeholder={hint}
            aria-label={hint}
            value={query}
            onChange={(e) => {
              search(e.target.value);
              fold(new Set());
              collapse(new Set());
              setPages(new Map());
            }}
            onKeyDown={(e) => e.stopPropagation()}
          />
          <div className="bim-summary">
            {groups.map(
              (items, i) =>
                items.length > 0 && (
                  <div key={i} className="bim-row">
                    {eye(items, category(categories[i]), {
                      categories: [categories[i]],
                    })}
                    <button
                      type="button"
                      className="bim-label"
                      title={t("Isolate ", "隔离 ") + category(categories[i])}
                      onClick={() =>
                        only(items, { categories: [items[0].category] })
                      }
                    >
                      <span>{category(categories[i])}</span>
                      <small>{items.length}</small>
                    </button>
                  </div>
                ),
            )}
          </div>
          {(index.other > 0 || index.empty > 0) && (
            <small>
              {t("Other", "未分类")} {index.other} ·{" "}
              {t("No geometry", "空几何")} {index.empty}
            </small>
          )}
          {current && (
            <div className="bim-info">
              <strong>{current.name}</strong> · {category(current.category)} ·{" "}
              {level(current)}
              {dims && (
                <div>
                  {dims.size} m{" "}
                  {dims.volume != null && " · ≈ " + dims.volume + " m³"}
                </div>
              )}
              {current.semantic && (
                <div>
                  {[
                    current.semantic.type,
                    current.semantic.subtype === "NOTDEFINED"
                      ? ""
                      : current.semantic.subtype,
                    current.semantic.tag,
                    current.semantic.guid,
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </div>
              )}
            </div>
          )}
          <div className="bim-scroll">
            {term && !all.some((i) => i.search.includes(term)) && (
              <small>{t("No matches", "无匹配构件")}</small>
            )}
            {index.levels.map((l) => {
              const items = term
                ? l.items.filter((i) => i.search.includes(term))
                : l.items;
              if (!items.length) return null;
              const open = !closed.has(l.key);
              return (
                <div key={l.key}>
                  <div className="bim-row bim-level">
                    {bim.sections && l.elevation != null && (
                      <button
                        type="button"
                        className="bim-cut"
                        title={t("Cut to storey", "楼层剖切")}
                        onClick={() =>
                          bim.sections?.cut(cutHeight(index.levels, l))
                        }
                      >
                        {t("Cut", "剖看")}
                      </button>
                    )}
                    {row(
                      items,
                      level(items[0]) +
                        (l.elevation == null ? "" : " · " + l.elevation + " m"),
                      open,
                      () => {
                        const n = new Set(closed);
                        if (open) n.add(l.key);
                        else n.delete(l.key);
                        collapse(n);
                      },
                      true,
                    )}
                  </div>
                  {open &&
                    categories.map((c) => {
                      const group = l.groups.get(c);
                      if (!group) return null;
                      const list = term
                        ? group.filter((i) => i.search.includes(term))
                        : group;
                      if (!list.length) return null;
                      const id = key(list[0]),
                        page = Math.min(
                          pages.get(id) ?? 0,
                          Math.floor((list.length - 1) / pageSize),
                        ),
                        show = term ? !folded.has(id) : pages.has(id);
                      const move = (p: number) =>
                        setPages(new Map(pages).set(id, p));
                      return (
                        <div key={c} className="bim-group">
                          <div className="bim-row">
                            {row(list, category(c), show, () => {
                              if (term) {
                                const n = new Set(folded);
                                if (show) n.add(id);
                                else n.delete(id);
                                fold(n);
                              } else if (show) {
                                const n = new Map(pages);
                                n.delete(id);
                                setPages(n);
                              } else move(0);
                            })}
                          </div>
                          {show &&
                            list
                              .slice(page * pageSize, (page + 1) * pageSize)
                              .map((i) => (
                                <div
                                  key={i.id}
                                  className="bim-row bim-item"
                                  aria-current={i === current}
                                >
                                  <button
                                    type="button"
                                    className="bim-label"
                                    ref={i === current ? active : undefined}
                                    title={i.name}
                                    onClick={() => {
                                      inspect(
                                        i.locked || !i.cache || i.mapped
                                          ? i.id
                                          : "",
                                      );
                                      if (bim.hidden.has(i.objectId))
                                        bim.update(toggle(bim.hidden, [i]));
                                      if (!i.mapped) bim.focus(i);
                                    }}
                                  >
                                    <Focus />
                                    <span>{i.name}</span>
                                  </button>
                                  {eye([i], i.name)}
                                  {solo([i], i.name)}
                                </div>
                              ))}
                          {show && list.length > pageSize && (
                            <div className="bim-row">
                              <button
                                type="button"
                                disabled={!page}
                                onClick={() => move(page - 1)}
                              >
                                ‹
                              </button>
                              {page + 1} / {Math.ceil(list.length / pageSize)}
                              <button
                                type="button"
                                disabled={(page + 1) * pageSize >= list.length}
                                onClick={() => move(page + 1)}
                              >
                                ›
                              </button>
                            </div>
                          )}
                        </div>
                      );
                    })}
                </div>
              );
            })}
          </div>
        </>
      )}
    </section>
  );
}
