import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { getReadableNodeTitle } from "../core/blueprint/blueprintReadability";
import type { AppLanguage } from "../i18n/index";
import { loadResearchRibbonProvenance, type ResearchRibbonProvenance } from "../plugins/researchRibbonProvenance";
import type { NodeCategory, NodeSpec } from "../types/blueprint";
import { buildGhRibbon, GH_RIBBON_TABS, type GhRibbonTab } from "./ghRibbonCatalog";
import "./GrasshopperRibbon.css";

interface Props {
  catalog: readonly NodeSpec[];
  language: AppLanguage;
  categoryColors: Record<NodeCategory, string>;
  onInsert: (spec: NodeSpec) => void;
  "data-testid"?: string;
}
type ProvenanceState = { status: "loading" | "failed" } |
  { status: "ready"; value: readonly ResearchRibbonProvenance[] };

function pinSummary(spec: NodeSpec) {
  const summary = (pins: NodeSpec["inputs"]) => pins.map(pin => `${pin.name}:${pin.pin_type}`).join(", ") || "∅";
  return `${summary(spec.inputs)} → ${summary(spec.outputs)}`;
}

export function GrasshopperRibbon({ catalog, language, categoryColors, onInsert, "data-testid": testId }: Props) {
  const zh = language === "zh-CN";
  const [active, setActive] = useState<GhRibbonTab>("Params");
  const [collapsed, setCollapsed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [provenance, setProvenance] = useState<ProvenanceState>({ status: "loading" });
  const id = useId();
  const tabs = useRef<Partial<Record<GhRibbonTab, HTMLButtonElement | null>>>({});
  useEffect(() => {
    let live = true;
    void loadResearchRibbonProvenance().then(value => {
      if (live) setProvenance({ status: "ready", value });
    }, () => {
      if (live) setProvenance({ status: "failed" });
    });
    return () => { live = false; };
  }, [attempt]);

  const ribbon = useMemo(() => provenance.status === "ready" ?
    buildGhRibbon(catalog, provenance.value) : null, [catalog, provenance]);

  const activate = (tab: GhRibbonTab) => { setActive(tab); setCollapsed(false); };
  const tabKey = (e: KeyboardEvent, index: number) => {
    const count = GH_RIBBON_TABS.length;
    const next = e.key === "ArrowRight" ? (index + 1) % count : e.key === "ArrowLeft" ? (index + count - 1) % count
      : e.key === "Home" ? 0 : e.key === "End" ? count - 1 : -1;
    if (next < 0) return;
    e.preventDefault();
    e.stopPropagation();
    const { id } = GH_RIBBON_TABS[next];
    activate(id);
    tabs.current[id]?.focus();
  };
  const busy = provenance.status === "loading" || (provenance.status === "ready" && !catalog.length);
  const collapse = collapsed ? (zh ? "展开组件栏" : "Expand component ribbon") :
    (zh ? "折叠组件栏" : "Collapse component ribbon");

  return (
    <div className="gh-ribbon" data-testid={testId}>
      <div className="gh-ribbon__header">
        <div className="gh-ribbon__tabs" role="tablist" aria-label={zh ? "Grasshopper 组件栏" : "Grasshopper component ribbon"}>
          {GH_RIBBON_TABS.map(({ id: tab, en, zh: local }, index) => (
            <button key={tab} ref={element => { tabs.current[tab] = element; }} type="button" role="tab"
              id={`${id}-${tab}`} aria-controls={`${id}-panel`} aria-selected={tab === active}
              tabIndex={tab === active ? 0 : -1} onClick={() => activate(tab)} onKeyDown={e => tabKey(e, index)}>
              {zh ? local : en}
            </button>
          ))}
        </div>
        <button className="gh-ribbon__collapse" type="button" aria-label={collapse} title={collapse}
          aria-controls={`${id}-panel`} aria-expanded={!collapsed} onClick={() => setCollapsed(value => !value)}>
          {collapsed ? "▾" : "▴"}
        </button>
      </div>
      <div className="gh-ribbon__groups" id={`${id}-panel`} role="tabpanel" aria-labelledby={`${id}-${active}`}
        aria-busy={busy} hidden={collapsed} data-gh-tab={active}>
        {provenance.status === "failed" ? (
          <div role="status" className="gh-ribbon__status">
            {zh ? "无法读取官方组件分类。" : "Could not load official component categories."}
            <button type="button" onClick={() => { setProvenance({ status: "loading" }); setAttempt(n => n + 1); }}>
              {zh ? "重试" : "Retry"}
            </button>
          </div>
        ) : busy ? <span role="status">{zh ? "正在加载组件…" : "Loading components…"}</span> :
          ribbon?.[active].map(group => (
            <section key={group.id} aria-label={zh ? group.zh : group.en} className="gh-ribbon__group"
              data-gh-plugin-id={active === "Research" ? group.id : undefined}>
              <span className="gh-ribbon__group-name">{zh ? group.zh : group.en}</span>
              <div className="gh-ribbon__tools">
                {group.specs.map(spec => {
                  const label = getReadableNodeTitle({ kind: spec.kind }, spec, language);
                  return <button key={spec.kind} type="button" data-gh-node-kind={spec.kind}
                    title={`${label} (${spec.kind})\n${pinSummary(spec)}`}
                    style={{ borderInlineStartColor: categoryColors[spec.category] }}
                    onClick={() => onInsert(spec)}>{label}</button>;
                })}
              </div>
            </section>
          ))}
        {!busy && ribbon?.[active].length === 0 &&
          <span role="status">{zh ? "此分类暂无组件" : "No components in this tab"}</span>}
      </div>
    </div>
  );
}
