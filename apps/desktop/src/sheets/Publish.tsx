import { useRef, useState, useEffect } from "react";
import { createPortal, flushSync } from "react-dom";
import { Paper } from "./Paper";
import { Content, type Data } from "./Content";
import { size, type Book } from "./model";
import { archive } from "./archive";
import { pdf } from "./pdf";
import "./publish.css";

function download(blob: Blob, name: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
export function Publish({
  book,
  north,
  data,
}: {
  book: Book;
  north: number;
  data: Data;
}) {
  const [open, show] = useState(false),
    [busy, set] = useState(false),
    [error, fail] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const mounted = useRef(true);
  const run = useRef<symbol | null>(null);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      run.current = null;
    };
  }, []);
  const t = (cn: string, en: string) => (data?.zh ? cn : en);
  const pages = Array.isArray(book?.pages) ? book.pages : [];
  async function publish(kind: "pdf" | "zip") {
    if (busy || !mounted.current) return;
    fail(false);
    const token = Symbol(kind);
    run.current = token;
    try {
      flushSync(() => {
        if (mounted.current) set(true);
      });
      if (document.fonts?.ready) await document.fonts.ready;
      if (!mounted.current || run.current !== token) return;
      const root = ref.current;
      if (!root) throw Error("preview");
      const roots = Array.from(
        root.querySelectorAll<SVGSVGElement>(":scope > section > svg"),
      );
      const pages = Array.isArray(book?.pages) ? book.pages : [];
      if (roots.length !== pages.length) throw Error("pages");
      const title =
        String(book?.project ?? "")
          .replace(/[\\/:*?"<>|]/g, "_")
          .slice(0, 80) || "Sheets";
      if (kind === "pdf") download(await pdf(roots), title + ".pdf");
      else {
        const bytes = archive(
          roots.map((root, i) => ({
            no: pages[i]?.no ?? "",
            svg: new XMLSerializer().serializeToString(root),
          })),
        );
        download(
          new Blob([new Uint8Array(bytes)], { type: "application/zip" }),
          title + ".zip",
        );
      }
      if (!mounted.current || run.current !== token) return;
    } catch (e) {
      console.error("Sheet export", e);
      if (mounted.current) fail(true);
    } finally {
      if (mounted.current && run.current === token) set(false);
    }
  }
  const actions = (
    <>
      <button disabled={busy || Boolean(data?.loading)} onClick={() => publish("pdf")}>
        PDF
      </button>
      <button disabled={busy || Boolean(data?.loading)} onClick={() => publish("zip")}>
        SVG ZIP
      </button>
      {error && <span role="alert">{t("发布失败", "Export failed")}</span>}
    </>
  );
  return (
    <>
      {actions}
      <button disabled={busy || Boolean(data?.loading)} onClick={() => show(true)}>
        {t("打印预览", "Print preview")}
      </button>
      {(open || busy) &&
        createPortal(
          <div
            ref={ref}
            className={"sheetProof" + (open ? "" : " sheetOffscreen")}
            role="dialog"
            aria-label={t("图册预览", "Sheet preview")}
            onKeyDown={(e) => {
              e.stopPropagation();
              if (e.key === "Escape") show(false);
            }}
          >
            <style>
              {pages
                .map((p, i) => {
                  const [w, h] = size(p);
                  return (
                    "@page sheet" +
                    i +
                    " {size:" +
                    w +
                    "mm " +
                    h +
                    "mm;margin:0}"
                  );
                })
                .join("\n")}
            </style>
            {open && (
              <header>
                {actions}
                <button onClick={() => window.print()}>
                  {t("打印", "Print")}
                </button>
                <button autoFocus onClick={() => show(false)}>
                  {t("返回排版", "Back")}
                </button>
              </header>
            )}
            {pages.map((p, i) => {
              const [w, h] = size(p);
              return (
                <section key={i} style={{ page: "sheet" + i }}>
                  <svg
                    xmlns="http://www.w3.org/2000/svg"
                    width={w + "mm"}
                    height={h + "mm"}
                    viewBox={`0 0 ${w} ${h}`}
                    fontFamily="Arial, Microsoft YaHei, sans-serif"
                    fill="#222"
                  >
                    <Paper book={book} p={p} north={north} zh={Boolean(data?.zh)}>
                      {p.blocks.map((b, j) => (
                        <g key={j} transform={`translate(${b.x} ${b.y})`}>
                          <Content b={b} data={data} scale={p.scale} />
                        </g>
                      ))}
                    </Paper>
                  </svg>
                </section>
              );
            })}
          </div>,
          document.body,
        )}
    </>
  );
}