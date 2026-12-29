import { useState, useRef } from "react";
import type { LayoutSheet } from "../viewport/drafting";
import {
  drag,
  fit,
  formats,
  page,
  scales,
  size,
  validBook,
  type Block,
  type Page,
  type Book,
} from "./model";
import { Content, useData, type Inputs } from "./Content";
import { Insert } from "./Insert";
import { Publish } from "./Publish";
import { Paper } from "./Paper";
import "./studio.css";
type Snapshot = { book: Book; index: number };
export function Studio({
  source,
  sheet,
  write,
  zh,
  north,
  close,
  legacy,
}: {
  source?: Inputs;
  sheet: LayoutSheet & { album?: Book };
  write: (s: LayoutSheet) => void;
  zh: boolean;
  north: number;
  close: () => void;
  legacy: () => void;
}) {
  const t = (cn: string, en: string) => (zh ? cn : en);
  const [initial] = useState<Book>(() => ({
    project: sheet?.project ?? "",
    pages: [page(1, zh, sheet?.date ?? "")],
  }));
  const northDeg = Number.isFinite(north) ? north : 0;
  const book: Book =
    sheet?.album && validBook(sheet.album) ? sheet.album : initial;
  const data = useData(source, book.pages, zh);
  const [index, select] = useState(0),
    [active, setActive] = useState(-1);
  const i = book.pages?.length
    ? Math.min(Math.max(0, index), book.pages.length - 1)
    : 0;
  const p = book.pages?.[i];
  const [w, h] = size(p ?? ({} as Page));
  const history = useRef<{ past: Snapshot[]; future: Snapshot[] }>({
    past: [],
    future: [],
  });
  const { past, future } = history.current;
  const [draft, previewState] = useState<Block>();
  const draftRef = useRef<Block>();
  const preview = (b?: Block) => {
    draftRef.current = b;
    previewState(b);
  };
  const gesture = useRef<{
    id: number;
    x: number;
    y: number;
    resize: boolean;
    b: Block;
    j: number;
  }>();
  if (!p) return null;
  function go(n: number) {
    select(n);
    setActive(-1);
    gesture.current = undefined;
    preview(undefined);
  }
  function put(next: Book, n: number) {
    const nextSheet = { ...(sheet ?? {}), album: next } as any;
    write(nextSheet);
    if (n !== i || next.pages.length !== book.pages.length) go(n);
  }
  function save(next: Book, n = i) {
    past.push({ book, index: i });
    if (past.length > 80) past.shift();
    future.length = 0;
    put(next, n);
  }
  function step(from: Snapshot[], to: Snapshot[]) {
    const next = from.pop();
    if (next) {
      to.push({ book, index: i });
      go(next.index);
      put(next.book, next.index);
    }
  }
  function change(patch: Partial<Page>) {
    const next = { ...p, ...patch };
    if (Array.isArray(next.blocks))
      next.blocks = next.blocks.map((b) => fit(next, b));
    save({ ...book, pages: book.pages.map((s, j) => (j === i ? next : s)) });
  }
  function move(n: number) {
    const pages = book.pages.slice();
    pages.splice(n, 0, ...pages.splice(i, 1));
    save({ ...book, pages }, n);
  }
  function add() {
    let n = 1;
    while (book.pages.some((a) => a.no === page(n, zh, "").no)) n++;
    save(
      { ...book, pages: [...book.pages, page(n, zh, p.date ?? sheet?.date ?? "")] },
      book.pages.length,
    );
  }
  const field = (
    key: "project" | "name" | "no" | "designer" | "date" | "revision",
    label: string,
  ) => {
    const value = key === "project" ? book.project : p[key];
    const safeValue = value ?? "";
    return (
      <label key={key}>
        {label}
        <input
          key={i + String(safeValue)}
          defaultValue={safeValue}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
          }}
          onBlur={(e) => {
            const v = e.target.value;
            if (v !== value)
              key === "project"
                ? save({ ...book, project: v })
                : change({ [key]: v });
          }}
        />
      </label>
    );
  };
  const block = p.blocks[active];
  return (
    <div
      className="tomoSheets"
      role="dialog"
      aria-label={t("图册", "Sheets")}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") close();
        if (
          (e.ctrlKey || e.metaKey) &&
          !["INPUT", "TEXTAREA"].includes((e.target as Element).tagName) &&
          ["z", "y"].includes(e.key.toLowerCase())
        ) {
          e.preventDefault();
          e.shiftKey || e.key === "y" ? step(future, past) : step(past, future);
        }
      }}
    >
      <header>
        <strong>{t("建筑图册", "Drawing set")}</strong>
        <button onClick={legacy}>{t("单页排版", "Single sheet")}</button>
        <button disabled={!past.length} onClick={() => step(past, future)}>
          {t("撤销", "Undo")}
        </button>
        <button disabled={!future.length} onClick={() => step(future, past)}>
          {t("重做", "Redo")}
        </button>
        <Publish book={book} north={north} data={data} />
        <span style={{ marginLeft: "auto" }}>
          {w} × {h} mm · N {northDeg}°
        </span>
        <button onClick={close}>{t("完成", "Done")}</button>
      </header>
      <aside>
        <button onClick={add}>＋ {t("新建页", "New sheet")}</button>
        {book.pages.map((a, j) => (
          <button key={j} aria-pressed={i === j} onClick={() => go(j)}>
            {a.no}　{a.name}
          </button>
        ))}
        <div>
          <button disabled={!i} onClick={() => move(i - 1)}>
            ↑
          </button>
          <button
            disabled={i === book.pages.length - 1}
            onClick={() => move(i + 1)}
          >
            ↓
          </button>
          <button
            disabled={book.pages.length === 1}
            onClick={() =>
              save(
                { ...book, pages: book.pages.filter((_, j) => j !== i) },
                Math.max(0, i - 1),
              )
            }
          >
            {t("删除页", "Delete")}
          </button>
        </div>
        <Insert
          source={source}
          data={data}
          p={p}
          apply={(patch, j) => {
            change(patch);
            setActive(j);
          }}
        />
      </aside>
      <svg
        viewBox={`0 0 ${w} ${h}`}
        onPointerDown={() => setActive(-1)}
        onPointerMove={(e) => {
          const g = gesture.current,
            m = e.currentTarget.getScreenCTM();
          if (g && g.id === e.pointerId && m && m.a && m.d)
            preview(
              drag(
                p,
                g.j,
                g.b,
                (e.clientX - g.x) / m.a,
                (e.clientY - g.y) / m.d,
                g.resize,
              ),
            );
        }}
        onLostPointerCapture={() => {
          gesture.current = undefined;
          preview(undefined);
        }}
        onPointerUp={(e) => {
          const g = gesture.current;
          const latest = draftRef.current;
          if (g && g.id === e.pointerId && latest)
            change({ blocks: p.blocks.map((a, j) => (j === g.j ? latest : a)) });
          gesture.current = undefined;
          preview(undefined);
        }}
      >
        <Paper book={book} p={p} north={northDeg} zh={zh}>
          {p.blocks.map((a, j) => {
            const b = j === active && draft ? draft : a;
            return (
              <g
                key={j}
                transform={`translate(${b.x} ${b.y})`}
                style={{ cursor: "move" }}
                onPointerDown={(e) => {
                  e.stopPropagation();
                  if (!e.isPrimary) return;
                  setActive(j);
                  const _svg = e.currentTarget.ownerSVGElement;
                  if (_svg) _svg.setPointerCapture(e.pointerId);
                  gesture.current = {
                    id: e.pointerId,
                    j,
                    b,
                    x: e.clientX,
                    y: e.clientY,
                    resize: (e.target as Element).hasAttribute("data-resize"),
                  };
                }}
              >
                <rect
                  width={b.w}
                  height={b.h}
                  fill="transparent"
                  stroke={j === active ? "#147bad" : "#aab1b5"}
                  strokeDasharray="2 1"
                  strokeWidth=".4"
                />
                <Content b={b} data={data} scale={p.scale} />
                {active === j && (
                  <rect
                    data-resize=""
                    x={b.w - 4}
                    y={b.h - 4}
                    width="5"
                    height="5"
                    fill="#147bad"
                    cursor="nwse-resize"
                  />
                )}
              </g>
            );
          })}
        </Paper>
      </svg>
      <aside>
        <select
          value={p.paper}
          onChange={(e) => change({ paper: e.target.value as Page["paper"] })}
        >
          {Object.keys(formats).map((f) => (
            <option key={f}>{f}</option>
          ))}
        </select>
        <button onClick={() => change({ portrait: !p.portrait })}>
          {p.portrait ? t("竖版", "Portrait") : t("横版", "Landscape")} ↻
        </button>
        {field("project", t("项目名称", "Project"))}
        {field("name", t("图名", "Title"))}
        {field("no", t("图号", "Number"))}
        <select
          value={p.scale}
          onChange={(e) => change({ scale: +e.target.value })}
        >
          {scales.map((s) => (
            <option key={s} value={s}>
              1:{s}
            </option>
          ))}
        </select>
        {field("date", t("日期", "Date"))}
        {field("revision", t("版本", "Revision"))}
        {field("designer", t("设计者", "Designer"))}
        <button
          onClick={() => {
            change({
              blocks: [
                ...(Array.isArray(p.blocks) ? p.blocks : []),
                {
                  x: 20,
                  y: 20 + (p.blocks?.length ?? 0) * 25,
                  w: 80,
                  h: 20,
                  text: t("说明", "Note"),
                },
              ],
            });
            setActive(p.blocks?.length ?? 0);
          }}
        >
          ＋ {t("文字块", "Note")}
        </button>
        {block && (
          <>
            {block.content === "section" && (
              <select
                value={block.scale ?? 0}
                onChange={(e) =>
                  change({
                    blocks: p.blocks.map((b, j) =>
                      j === active
                        ? { ...b, scale: +e.target.value || undefined }
                        : b,
                    ),
                  })
                }
              >
                <option value="0">{t("跟随图签", "Sheet scale")}</option>
                {scales.map((n) => (
                  <option key={n} value={n}>
                    1:{n}
                  </option>
                ))}
              </select>
            )}
            {block.content &&
              ["structure", "openings", "summary"].includes(block.content) && (
                <label>
                  {t("起始行", "First row")}
                  <input
                    type="number"
                    min="1"
                    value={(block.offset ?? 0) + 1}
                    onChange={(e) =>
                      change({
                        blocks: p.blocks.map((b, j) =>
                          j === active
                            ? {
                                ...b,
                                offset: Math.max(
                                  0,
                                  Math.floor(+e.target.value) - 1,
                                ),
                              }
                            : b,
                        ),
                      })
                    }
                  />
                </label>
              )}
            <textarea
              rows={3}
              key={i + "-" + active + (block?.text ?? "")}
              defaultValue={block?.text ?? ""}
              onBlur={(e) => {
                if (block.text !== e.target.value)
                  change({
                    blocks: p.blocks.map((b, j) =>
                      j === active ? { ...b, text: e.target.value } : b,
                    ),
                  });
              }}
            />
            <button
              onClick={() => {
                change({ blocks: p.blocks.filter((_, j) => j !== active) });
                setActive(-1);
              }}
            >
              {t("删除块", "Remove block")}
            </button>
          </>
        )}
      </aside>
    </div>
  );
}
