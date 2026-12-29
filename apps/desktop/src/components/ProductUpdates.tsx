import { useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { createPortal } from "react-dom";
import type { AppLanguage } from "../i18n/index";
import packageJson from "../../package.json";

/*
 * Product updates: unobtrusive brand button in the menu bar opening a native
 * <dialog> (portal + showModal, so Esc/backdrop/close all work natively and
 * focus stays trapped). Progress image + release history + milestones are
 * loaded lazily on first open; markdown is rendered as plain React text.
 */

export interface ProductUpdatesProps {
  language?: AppLanguage;
}

interface Entry {
  text: string;
  done?: boolean;
}

interface Section {
  heading: string;
  items: Entry[];
}

const VERSION = `v${packageJson.version}`;
const PROGRESS_SRC = import.meta.env.BASE_URL + "progress.svg";

/** Parse "## heading" sections with plain "- " bullets (roadmap: "- [x] "). */
function parseSections(raw: string, milestones: boolean): Section[] {
  const sections: Section[] = [];
  let current: Section | null = null;
  const ensure = (): Section => {
    if (!current) {
      current = { heading: "", items: [] };
      sections.push(current);
    }
    return current;
  };
  for (const rawLine of raw.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (line.startsWith("## ")) {
      current = { heading: line.slice(3).trim(), items: [] };
      sections.push(current);
      continue;
    }
    const milestone = milestones ? line.match(/^- \[(x|X| )\] (.+)$/) : null;
    if (milestone) {
      ensure().items.push({ text: milestone[2], done: milestone[1].toLowerCase() === "x" });
    } else if (line.startsWith("- ")) {
      ensure().items.push({ text: line.slice(2) });
    }
  }
  return sections.filter((section) => section.heading || section.items.length > 0);
}

const brandStyle: CSSProperties = {
  background: "transparent",
  border: 0,
  borderLeft: "1px solid var(--line)",
  padding: "2px 2px 2px 10px",
  font: "inherit",
  color: "inherit",
  cursor: "pointer",
  borderRadius: 3,
};

const dialogStyle: CSSProperties = {
  width: "min(720px, 94vw)",
  maxHeight: "90vh",
  padding: 0,
  overflow: "hidden",
  background: "#171b21",
  color: "#e6ebf2",
  border: "1px solid #2c333e",
  borderRadius: 10,
  boxShadow: "0 18px 60px rgba(0,0,0,0.55)",
  fontFamily: "Segoe UI, system-ui, sans-serif",
  fontSize: 13,
};

const scrollStyle: CSSProperties = {
  maxHeight: "42vh",
  overflowY: "auto",
  paddingRight: 6,
};

export function ProductUpdates({
  language,
  openRequest,
}: ProductUpdatesProps & { openRequest?: number }) {
  const zh = language === "zh-CN";
  const [open, setOpen] = useState(false);
  const [changelog, setChangelog] = useState<Section[] | null>(null);
  const [roadmap, setRoadmap] = useState<Section[] | null>(null);
  const [failed, setFailed] = useState(false);
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const attemptedRef = useRef(false);
  const loadSeqRef = useRef(0);
  const lastOpenRequestRef = useRef(openRequest ?? 0);

  // External open requests (e.g. Help > "Updates & progress" in the menu bar,
  // available even when the brand button is CSS-hidden under 920px). Each
  // counter increment opens this same dialog; the initial value must not.
  useEffect(() => {
    if (openRequest === undefined || lastOpenRequestRef.current === openRequest) return;
    lastOpenRequestRef.current = openRequest;
    setOpen(true);
  }, [openRequest]);

  useEffect(() => {
    if (!open) return;
    const dialog = dialogRef.current;
    if (dialog && !dialog.open) dialog.showModal();
    if (attemptedRef.current) return;
    attemptedRef.current = true;
    // Generation guard: closing (or reopening) invalidates this load, so a
    // late-resolving stale promise can neither set state nor block a retry.
    const loadId = ++loadSeqRef.current;
    let cancelled = false;
    let completed = false;
    setFailed(false);
    Promise.all([
      import("../../../../CHANGELOG.md?raw"),
      import("../../../../ROADMAP.md?raw"),
    ])
      .then(([log, map]) => {
        if (cancelled || loadSeqRef.current !== loadId) return;
        completed = true;
        setFailed(false);
        setChangelog(parseSections(log.default, false));
        setRoadmap(parseSections(map.default, true));
      })
      .catch(() => {
        if (cancelled || loadSeqRef.current !== loadId) return;
        attemptedRef.current = false;
        setFailed(true);
      });
    return () => {
      cancelled = true;
      if (loadSeqRef.current === loadId) loadSeqRef.current += 1;
      // Close-before-import-completes must not suppress the next open:
      // only a completed load keeps attemptedRef set.
      if (!completed) attemptedRef.current = false;
    };
  }, [open]);

  useEffect(
    () => () => {
      if (dialogRef.current?.open) dialogRef.current.close();
    },
    [],
  );

  const closeDialog = () => {
    if (dialogRef.current?.open) dialogRef.current.close();
    else setOpen(false);
  };

  const title = zh ? "产品更新" : "Product updates";
  const closeLabel = zh ? "关闭" : "Close";
  const brandLabel = zh ? `查看产品更新（${VERSION}）` : `View product updates (${VERSION})`;

  const renderSection = (section: Section, index: number, milestones: boolean) => (
    <section key={`${section.heading}-${index}`} style={{ marginBottom: 14 }}>
      {section.heading ? (
        <h4 style={{ margin: "0 0 6px", fontSize: 13, fontWeight: 600 }}>{section.heading}</h4>
      ) : null}
      <ul
        style={
          milestones
            ? { margin: 0, padding: 0, listStyle: "none", lineHeight: 1.55 }
            : { margin: 0, paddingLeft: 18, lineHeight: 1.55 }
        }
      >
        {section.items.map((item, itemIndex) => (
          <li key={`${item.text}-${itemIndex}`}>
            {milestones ? (
              <>
                <span aria-hidden="true" style={{ color: item.done ? "#3fb68b" : "#9aa4b2" }}>
                  {item.done ? "✓ " : "○ "}
                </span>
                <span className="pu-sr">{item.done ? (zh ? "已完成" : "Done") : zh ? "未完成" : "Pending"}</span>
              </>
            ) : null}
            {item.text}
          </li>
        ))}
      </ul>
    </section>
  );

  const loading = !failed && !changelog && !roadmap;

  return (
    <>
      <button
        type="button"
        className="rhino-menu-bar__brand pu-brand"
        style={brandStyle}
        onClick={() => setOpen(true)}
        aria-label={brandLabel}
        title={brandLabel}
      >
        TOMO3D · 图谋 <span style={{ opacity: 0.75 }}>{VERSION}</span>
      </button>
      {open
        ? createPortal(
            <dialog
              ref={dialogRef}
              className="pu-dialog"
              style={dialogStyle}
              aria-labelledby="product-updates-title"
              onClose={() => setOpen(false)}
              onKeyDown={(event) => {
                // Modal isolation: don't let shortcuts (or Escape) reach the
                // window-level handlers in App while this dialog is open.
                event.stopPropagation();
                if (event.key === "Escape" && !event.nativeEvent.isComposing) {
                  event.preventDefault();
                  closeDialog();
                }
              }}
              onClick={(event) => {
                if (event.target === dialogRef.current) closeDialog();
              }}
            >
              <style>{`
                .pu-dialog::backdrop{background:rgba(8,10,14,0.62)}
                .pu-sr{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap}
                .pu-dialog button:focus-visible,.pu-brand:focus-visible{outline:2px solid #1f6feb;outline-offset:2px}
              `}</style>
              <div style={{ display: "flex", alignItems: "center", gap: 12, padding: "14px 18px", borderBottom: "1px solid #2c333e" }}>
                <h2 id="product-updates-title" style={{ margin: 0, fontSize: 16, fontWeight: 600, flex: 1 }}>
                  {title} <span style={{ color: "#9aa4b2", fontSize: 12, fontWeight: 400 }}>{VERSION}</span>
                </h2>
                <button
                  type="button"
                  onClick={closeDialog}
                  aria-label={closeLabel}
                  title={closeLabel}
                  style={{
                    background: "transparent",
                    border: "1px solid #2c333e",
                    borderRadius: 6,
                    color: "#e6ebf2",
                    width: 30,
                    height: 30,
                    fontSize: 16,
                    lineHeight: 1,
                    cursor: "pointer",
                  }}
                >
                  <span aria-hidden="true">×</span>
                </button>
              </div>
              <div style={{ padding: "14px 18px 18px", overflowY: "auto", maxHeight: "calc(90vh - 61px)" }}>
                <figure style={{ margin: "0 0 16px" }}>
                  <img
                    src={PROGRESS_SRC}
                    width={400}
                    height={32}
                    alt={zh ? "里程碑完成进度图" : "Milestone completion progress chart"}
                    style={{ display: "block", width: "100%", maxWidth: 400, height: "auto" }}
                  />
                  <figcaption style={{ marginTop: 6, color: "#9aa4b2", fontSize: 12 }}>
                    里程碑完成比例，不代表工作量
                  </figcaption>
                </figure>
                {failed ? (
                  <p role="alert" style={{ color: "#e5534b" }}>
                    {zh ? "暂时无法加载更新内容。" : "Could not load updates right now."}
                  </p>
                ) : loading ? (
                  <p role="status" style={{ color: "#9aa4b2" }}>
                    {zh ? "加载中…" : "Loading…"}
                  </p>
                ) : null}
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "repeat(auto-fit, minmax(min(260px, 100%), 1fr))",
                    gap: 20,
                  }}
                >
                  <section aria-label={zh ? "更新记录" : "Release history"}>
                    <h3 style={{ margin: "0 0 10px", fontSize: 14, fontWeight: 600 }}>
                      {zh ? "更新记录" : "Release history"}
                    </h3>
                    <div style={scrollStyle}>
                      {changelog && changelog.length > 0
                        ? changelog.map((section, index) => renderSection(section, index, false))
                        : !loading && !failed
                          ? <p style={{ color: "#9aa4b2" }}>{zh ? "暂无内容。" : "No content yet."}</p>
                          : null}
                    </div>
                  </section>
                  <section aria-label={zh ? "里程碑" : "Milestones"}>
                    <h3 style={{ margin: "0 0 10px", fontSize: 14, fontWeight: 600 }}>
                      {zh ? "里程碑" : "Milestones"}
                    </h3>
                    <div style={scrollStyle}>
                      {roadmap && roadmap.length > 0
                        ? roadmap.map((section, index) => renderSection(section, index, true))
                        : !loading && !failed
                          ? <p style={{ color: "#9aa4b2" }}>{zh ? "暂无内容。" : "No content yet."}</p>
                          : null}
                    </div>
                  </section>
                </div>
              </div>
            </dialog>,
            document.body,
          )
        : null}
    </>
  );
}

export default ProductUpdates;
