import { ChevronDown, ChevronRight, Pin, X } from "lucide-react";
import { useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import "./SketchUpTray.css";
import { ProductFeedback } from "../ProductFeedback";

export type SketchUpTraySection = "layers" | "materials" | "environment" | "shadows" | "scenes";
export type SketchUpTrayOpenSections = Record<SketchUpTraySection, boolean>;
export interface SketchUpTrayLabels {
  title: string;
  layers: string;
  materials: string;
  environment: string;
  scenes: string;
  shadows: string;
  pin: string;
  close: string;
  closeSection: (name: string) => string;
}

export interface SketchUpTrayProps {
  layers: ReactNode;
  materials: ReactNode;
  environment: ReactNode;
  scenes?: ReactNode;
  tomoai?: ReactNode;
  shadows: ReactNode;
  language?: "en" | "zh-CN";
  labels?: Partial<SketchUpTrayLabels>;
  /** Pin preference, if managed by the workbench. This does not change layout by itself. */
  pinned?: boolean;
  onPinnedChange?: (pinned: boolean) => void;
  onClose?: () => void;
  /** Populated fields are externally controlled; omitted fields keep local state. */
  openSections?: Partial<SketchUpTrayOpenSections>;
  onOpenSectionsChange?: (open: SketchUpTrayOpenSections) => void;
  /** When provided, the workbench can restore an individually dismissed section. */
  closedSections?: readonly SketchUpTraySection[];
  onClosedSectionsChange?: (closed: readonly SketchUpTraySection[]) => void;
  onCloseSection?: (section: SketchUpTraySection) => void;
}

const standard = ["layers", "materials", "environment", "shadows"] as const;
const initiallyOpen: SketchUpTrayOpenSections = { layers: true, materials: true, environment: true, shadows: true, scenes:false };
const copy: Record<NonNullable<SketchUpTrayProps["language"]>, SketchUpTrayLabels> = {
  "zh-CN": {
    title: "默认面板", layers: "图层", materials: "材质", environment: "环境", shadows: "阴影", scenes:"场景",
    pin: "固定面板", close: "关闭面板", closeSection: name => `关闭${name}`,
  },
  en: {
    title: "Default Tray", layers: "Tags", materials: "Materials", environment: "Environment", shadows: "Shadows", scenes:"Scenes",
    pin: "Pin tray", close: "Close tray", closeSection: name => `Close ${name}`,
  },
};

function keepTrayKeysLocal(event: KeyboardEvent<HTMLElement>) {
  // Keep native activation/traversal and the panel's own controls. Don't send
  // Enter, Tab, Delete, or an object clipboard shortcut to the model behind it.
  const objectKeys = /^[acvdh]$/i;
  if ((!event.altKey && !event.metaKey && !event.ctrlKey) ||
      ((event.metaKey || event.ctrlKey) && objectKeys.test(event.key))) event.stopPropagation();
}

/** Workbench-owned slot bodies; the tray owns their window chrome. */
export function SketchUpTray({
  layers, materials, environment, shadows, scenes, tomoai, language = "zh-CN", labels,
  pinned, onPinnedChange, onClose, openSections, onOpenSectionsChange,
  closedSections, onClosedSectionsChange, onCloseSection,
}: SketchUpTrayProps) {
  const instance = useId();
  const [localOpen, setLocalOpen] = useState(initiallyOpen);
  const [localClosed, setLocalClosed] = useState<readonly SketchUpTraySection[]>([]);
  const [localPinned, setLocalPinned] = useState(true);
  const [trayDismissed, setTrayDismissed] = useState(false);
  const disclosures = useRef<Partial<Record<SketchUpTraySection, HTMLButtonElement | null>>>({});
  const pinButton = useRef<HTMLButtonElement>(null);
  if (trayDismissed) return null;

  const text = { ...copy[language], ...labels };
  const open = {
    layers: openSections?.layers ?? localOpen.layers,
    materials: openSections?.materials ?? localOpen.materials,
    environment: openSections?.environment ?? localOpen.environment,
    scenes: openSections?.scenes ?? localOpen.scenes,
    shadows: openSections?.shadows ?? localOpen.shadows,
  };
  const closed = closedSections ?? localClosed;
  const isPinned = pinned ?? localPinned;
  const sectionIds:SketchUpTraySection[]= scenes ? [...standard,"scenes"] : [...standard];
  const content = { layers, materials, environment, shadows, scenes };

  function toggle(section: SketchUpTraySection) {
    const next = { ...open, [section]: !open[section] };
    if (openSections?.[section] === undefined) setLocalOpen(current => ({ ...current, [section]: next[section] }));
    onOpenSectionsChange?.(next);
  }

  function closeSection(section: SketchUpTraySection) {
    const next = [...closed, section];
    // A dismissed title can't retain keyboard focus. Prefer the next surviving
    // disclosure; wrap to the previous one or the tray pin when none remain.
    const i = sectionIds.indexOf(section);
    const neighbor = [...sectionIds.slice(i + 1), ...sectionIds.slice(0, i).reverse()]
      .find(id => !next.includes(id));
    (neighbor ? disclosures.current[neighbor] : pinButton.current)?.focus();
    if (closedSections === undefined) setLocalClosed(next);
    onClosedSectionsChange?.(next);
    onCloseSection?.(section);
  }

  return (
    <aside className="tomo-su-tray" aria-label={text.title}
      data-pinned={isPinned} onKeyDown={keepTrayKeysLocal}>
      <div className="tomo-su-tray__title-bar">
        <span className="tomo-su-tray__title">{text.title}</span>
        <button ref={pinButton} className="tomo-su-tray__icon" type="button"
          aria-label={text.pin} title={text.pin} aria-pressed={isPinned}
          onClick={() => {
            if (pinned === undefined) setLocalPinned(!isPinned);
            onPinnedChange?.(!isPinned);
          }}>
          <Pin aria-hidden="true" focusable="false" size={14} strokeWidth={1.5} />
        </button>
        <button className="tomo-su-tray__icon" type="button" aria-label={text.close} title={text.close}
          onClick={() => onClose ? onClose() : setTrayDismissed(true)}>
          <X aria-hidden="true" focusable="false" size={15} strokeWidth={1.6} />
        </button>
      </div>
      <div className="tomo-su-tray__scroll">
        {tomoai && <details className="tomo-su-tray__section"><summary className="tomo-su-tray__section-bar" style={{padding:"10px",cursor:"pointer"}}>TOMOAI</summary><div className="tomo-su-tray__section-body">{tomoai}</div></details>}
        {sectionIds.map(section => {
          const headingId = `${instance}-${section}-title`;
          const regionId = `${instance}-${section}-body`;
          const Chevron = open[section] ? ChevronDown : ChevronRight;
          const dismissLabel = text.closeSection(text[section]);
          return (
            <section key={section} className="tomo-su-tray__section" hidden={closed.includes(section)}>
              <div className="tomo-su-tray__section-bar">
                <h3 className="tomo-su-tray__section-title">
                  <button ref={el => { disclosures.current[section] = el; }}
                    className="tomo-su-tray__disclosure" type="button" id={headingId}
                    aria-controls={regionId} aria-expanded={open[section]} onClick={() => toggle(section)}>
                    <Chevron aria-hidden="true" focusable="false" size={14} strokeWidth={1.6} />
                    <span>{text[section]}</span>
                  </button>
                </h3>
                <button type="button" className="tomo-su-tray__icon" aria-label={dismissLabel}
                  title={dismissLabel} onClick={() => closeSection(section)}>
                  <X aria-hidden="true" focusable="false" size={13} strokeWidth={1.6} />
                </button>
              </div>
              <div className="tomo-su-tray__section-body" id={regionId} role="region"
                aria-labelledby={headingId} hidden={!open[section]}>
                {content[section]}
              </div>
            </section>
          );
        })}
      </div>
      <ProductFeedback language={language}/>
    </aside>
  );
}

export default SketchUpTray;
