import { useEffect, useRef, useState } from "react";
import type { CSSProperties, PointerEvent } from "react";
import { Pause, Play, Sun, X } from "lucide-react";
import {
  DEFAULT_SUN_STUDY_STATE,
  SUN_SITE_PRESETS,
  createSunStudyState,
  computeSolarPosition,
  daysInMonth,
  formatSolarTime,
  patchSunStudyState,
  solarPositionForState,
} from "../rhino/sunStudy";
import type { SunStudyState } from "../rhino/sunStudy";
import type { AppLanguage } from "../i18n/index";

/*
 * Wave Q-20B: Rhino 9 Sun & Shadow Study floating HUD panel (lazy chunk).
 * Compact dark card anchored top-right of the viewport; every control
 * edits one canonical `SunStudyState` and reports the change via
 * `onChange` so App can sync `rhinoOptions.render` live. Controlled via
 * `state` (alias `value`); falls back to internal state when uncontrolled.
 */

export type { SunStudyState };

export interface SunStudyPanelProps {
  state?: SunStudyState;
  /** Alias for `state`. */
  value?: SunStudyState;
  /** Initial state for the uncontrolled mode. */
  initialState?: SunStudyState;
  onChange?: (next: SunStudyState) => void;
  /** Alias for `onChange`. */
  onStateChange?: (next: SunStudyState) => void;
  onClose?: () => void;
  language?: AppLanguage;
  open?: boolean;
}

const MONTHS_EN = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS_ZH = [
  "1月", "2月", "3月", "4月", "5月", "6月",
  "7月", "8月", "9月", "10月", "11月", "12月",
];

const QUICK_DATES: Array<{ month: number; day: number; en: string; zh: string; title: string }> = [
  { month: 6, day: 21, en: "Jun 21 · Summer Solstice", zh: "6月21日 · 夏至", title: "Jun 21 Summer Solstice" },
  { month: 9, day: 22, en: "Sep 22 · Equinox", zh: "9月22日 · 秋分", title: "Sep 22 Equinox" },
  { month: 12, day: 21, en: "Dec 21 · Winter Solstice", zh: "12月21日 · 冬至", title: "Dec 21 Winter Solstice" },
];

const panelStyle: CSSProperties = {
  position: "absolute",
  top: 12,
  right: 12,
  zIndex: 40,
  width: 330,
  maxWidth: "calc(100% - 24px)",
  boxSizing: "border-box",
  padding: "8px 10px 10px",
  borderRadius: 8,
  border: "1px solid rgba(255,255,255,0.16)",
  background: "rgba(24, 28, 35, 0.94)",
  color: "#e8edf4",
  boxShadow: "0 8px 24px rgba(0,0,0,0.45)",
  backdropFilter: "blur(6px)",
  fontSize: 12,
  userSelect: "none",
};

const headerStyle: CSSProperties = {
  display: "flex",
  alignItems: "center",
  gap: 6,
  fontWeight: 600,
  letterSpacing: 0.02,
  marginBottom: 6,
};

const rowStyle: CSSProperties = {
  display: "flex",
  alignItems: "center",
  gap: 6,
  padding: "2px 0",
};

const labelStyle: CSSProperties = {
  width: 78,
  flexShrink: 0,
  color: "#c8d2e0",
};

const valueStyle: CSSProperties = {
  width: 52,
  flexShrink: 0,
  textAlign: "right",
  fontVariantNumeric: "tabular-nums",
  color: "#ffd166",
};

const selectStyle: CSSProperties = {
  flex: 1,
  minWidth: 0,
  background: "rgba(255,255,255,0.08)",
  color: "#e8edf4",
  border: "1px solid rgba(255,255,255,0.18)",
  borderRadius: 4,
  fontSize: 12,
  padding: "2px 4px",
};

const chipStyle: CSSProperties = {
  flex: 1,
  padding: "3px 2px",
  fontSize: 10.5,
  borderRadius: 4,
  border: "1px solid rgba(255,255,255,0.18)",
  background: "rgba(255,255,255,0.07)",
  color: "#e8edf4",
  cursor: "pointer",
};

const closeBtnStyle: CSSProperties = {
  display: "grid",
  placeItems: "center",
  width: 20,
  height: 20,
  borderRadius: 4,
  border: "none",
  background: "transparent",
  color: "#c8d2e0",
  cursor: "pointer",
  padding: 0,
  flexShrink: 0,
};

function CoordinateInput({ value, label, limit, testId, onCommit }: {
  value: number; label: string; limit: number; testId: string; onCommit: (value: number) => void;
}) {
  const [draft, setDraft] = useState(String(value));
  const cancel = useRef(false);
  useEffect(() => setDraft(String(value)), [value]);
  const numeric = Number(draft);
  const valid = draft.trim() !== "" && Number.isFinite(numeric) && Math.abs(numeric) <= limit;
  return <input
    type="number" inputMode="decimal" min={-limit} max={limit} step="any"
    aria-label={label} aria-invalid={!valid || undefined} data-testid={testId}
    style={{ ...selectStyle, textAlign: "right" }}
    value={draft}
    onChange={e => setDraft(e.currentTarget.value)}
    onKeyDown={e => {
      if (e.key === "Escape") { e.preventDefault(); cancel.current = true; e.currentTarget.blur(); }
      if (e.key === "Enter") { e.preventDefault(); e.currentTarget.blur(); }
    }}
    onBlur={() => {
      if (!cancel.current && valid && numeric !== value) onCommit(numeric);
      else setDraft(String(value));
      cancel.current = false;
    }}
  />;
}

const daylightX0 = 14;
const daylightX1 = 138;
const horizonY = 78;
const chartY = (altitude: number) => horizonY - Math.max(0, altitude) / 90 * 64;
const displayHour = (hour: number) => hour === 24 ? "24:00" : formatSolarTime(hour);

export function SunStudyPanel(props: SunStudyPanelProps): JSX.Element | null {
  const { onChange, onStateChange, onClose, language, open } = props;
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const tr = (en: string, zh: string): string => (lang === "zh-CN" ? zh : en);

  const controlled = props.state ?? props.value;
  const [internalState, setInternalState] = useState<SunStudyState>(() =>
    createSunStudyState(props.initialState ?? DEFAULT_SUN_STUDY_STATE),
  );
  const current: SunStudyState = controlled ? createSunStudyState(controlled) : internalState;

  const currentRef = useRef(current);
  currentRef.current = current;

  const update = (patch: Partial<SunStudyState>) => {
    const next = patchSunStudyState(currentRef.current, patch);
    currentRef.current = next;
    if (!controlled) setInternalState(next);
    onChange?.(next);
    onStateChange?.(next);
  };

  const [playing, setPlaying] = useState(false);
  useEffect(() => {
    if (!playing || open === false) return undefined;
    const id = window.setInterval(() => {
      const state = currentRef.current;
      const daylight = solarPositionForState(state);
      if (daylight.daylightHours <= 0) { setPlaying(false); return; }
      const hour = state.solarHour + 0.25;
      update({ solarHour: hour < daylight.sunriseHour || hour > daylight.sunsetHour
        ? daylight.sunriseHour : hour });
    }, 140);
    return () => window.clearInterval(id);
    // `update` reads the latest state through currentRef; re-subscribing is
    // only needed when play/pause flips.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playing, open]);

  if (open === false) return null;

  const pos = solarPositionForState(current);
  const hasDaylight = pos.daylightHours > 0;
  const inDaylight = hasDaylight && current.solarHour >= pos.sunriseHour && current.solarHour <= pos.sunsetHour;
  const polarDay = pos.daylightHours === 24;
  const normalized = hasDaylight ? Math.min(1, Math.max(0, (current.solarHour - pos.sunriseHour) / pos.daylightHours)) : 0;
  const sunX = daylightX0 + normalized * (daylightX1 - daylightX0);
  const sunY = chartY(pos.altitudeDeg);
  // Plot the actual altitude over the day's daylight interval (including
  // polar day), rather than a fixed semicircle unrelated to the model.
  const daylightPath = hasDaylight ? Array.from({ length: 49 }, (_, i) => {
    const fraction = i / 48;
    const hour = pos.sunriseHour + fraction * pos.daylightHours;
    const altitude = computeSolarPosition(current.latitudeDeg, current.month, current.day, hour, current.northAngleDeg).altitudeDeg;
    return `${i ? "L" : "M"} ${daylightX0 + fraction * (daylightX1 - daylightX0)} ${chartY(altitude)}`;
  }).join(" ") : "";
  const chooseDaylight = (hour: number) => {
    if (!hasDaylight) return;
    setPlaying(false);
    update({ solarHour: Math.min(pos.sunsetHour, Math.max(pos.sunriseHour, hour)) });
  };
  const selectDiagramPoint = (event: PointerEvent<SVGGElement>) => {
    const svg = event.currentTarget.ownerSVGElement;
    const transform = svg?.getScreenCTM();
    if (!transform) return;
    const point = new DOMPoint(event.clientX, event.clientY).matrixTransform(transform.inverse());
    const ratio = Math.min(1, Math.max(0, (point.x - daylightX0) / (daylightX1 - daylightX0)));
    chooseDaylight(pos.sunriseHour + ratio * pos.daylightHours);
  };
  // Compass needle (right circle): geographic azimuth + north rotation.
  const needleDeg = (((pos.azimuthDeg + current.northAngleDeg) % 360) + 360) % 360;

  const dayOptions = Array.from({ length: daysInMonth(current.month) }, (_, i) => i + 1);
  const cityValue = SUN_SITE_PRESETS.some((p) => p.name === current.city) ? current.city : "__custom__";

  return (
    <div
      style={panelStyle}
      data-testid="sun-study-panel"
      role="group"
      onKeyDown={e => e.stopPropagation()}
      aria-label={tr("Sun & Shadow Study", "太阳与阴影研究")}
    >
      <div style={headerStyle}>
        <Sun size={13} style={{ color: "#ffd166", flexShrink: 0 }} />
        <span style={{ flex: 1 }}>{tr("Sun & Shadow Study", "太阳与阴影研究")}</span>
        {onClose ? (
          <button
            type="button"
            onClick={onClose}
            aria-label={tr("Close Sun Study panel", "关闭太阳研究面板")}
            title={tr("Close", "关闭")}
            data-testid="sun-study-close"
            style={closeBtnStyle}
          >
            <X size={13} />
          </button>
        ) : null}
      </div>

      <div style={rowStyle}>
        <span style={labelStyle}>{tr("City", "城市")}</span>
        <select
          style={selectStyle}
          aria-label={tr("City preset", "城市预设")}
          data-testid="sun-study-city"
          value={cityValue}
          onChange={(e) => {
            const name = e.currentTarget.value;
            if (name === "__custom__") {
              update({ city: "" });
              return;
            }
            const preset = SUN_SITE_PRESETS.find((p) => p.name === name);
            if (preset) update({ city: preset.name, latitudeDeg: preset.latitudeDeg, longitudeDeg: preset.longitudeDeg });
          }}
        >
          <option value="__custom__">{tr("Custom location", "自定义经纬度")}</option>
          {SUN_SITE_PRESETS.map((p) => (
            <option key={p.name} value={p.name}>
              {lang === "zh-CN" ? p.nameZh : p.name} ({p.latitudeDeg.toFixed(2)}°)
            </option>
          ))}
        </select>
      </div>

      <div style={rowStyle}>
        <span style={labelStyle}>{tr("Latitude", "纬度")}</span>
        <CoordinateInput value={current.latitudeDeg} limit={90} label={tr("Latitude degrees", "纬度（度）")}
          testId="sun-study-latitude" onCommit={latitudeDeg => update({ latitudeDeg, city: "" })} />
        <span>°</span>
      </div>
      <div style={rowStyle}>
        <span style={labelStyle}>{tr("Longitude", "经度")}</span>
        <CoordinateInput value={current.longitudeDeg} limit={180} label={tr("Longitude degrees", "经度（度）")}
          testId="sun-study-longitude" onCommit={longitudeDeg => update({ longitudeDeg, city: "" })} />
        <span>°</span>
      </div>
      <small style={{ color: "#9fb0c3" }}>{tr(
        "Local solar time (no civil time zone offset).", "使用当地太阳时（不含民用时区偏移）。"
      )}</small>

      <div style={rowStyle}>
        <span style={labelStyle}>{tr("Month / Day", "月 / 日")}</span>
        <select
          style={selectStyle}
          aria-label={tr("Month", "月份")}
          data-testid="sun-study-month"
          value={current.month}
          onChange={(e) =>
            update({ month: Number(e.currentTarget.value) })
          }
        >
          {MONTHS_EN.map((m, i) => (
            <option key={m} value={i + 1}>
              {lang === "zh-CN" ? MONTHS_ZH[i] : m}
            </option>
          ))}
        </select>
        <select
          style={selectStyle}
          aria-label={tr("Day", "日期")}
          data-testid="sun-study-day"
          value={Math.min(current.day, daysInMonth(current.month))}
          onChange={(e) => update({ day: Number(e.currentTarget.value) })}
        >
          {dayOptions.map((d) => (
            <option key={d} value={d}>
              {d}
            </option>
          ))}
        </select>
      </div>

      <div style={{ display: "flex", gap: 6, padding: "2px 0 4px" }}>
        {QUICK_DATES.map((q) => (
          <button
            key={q.title}
            type="button"
            style={{
              ...chipStyle,
              ...(current.month === q.month && current.day === q.day
                ? { background: "rgba(255,209,102,0.28)", borderColor: "rgba(255,209,102,0.6)" }
                : {}),
            }}
            title={q.title}
            data-testid={`sun-study-quick-${q.month}-${q.day}`}
            onClick={() => update({ month: q.month, day: q.day })}
          >
            {lang === "zh-CN" ? q.zh : q.en}
          </button>
        ))}
      </div>

      <div style={rowStyle}>
        <span style={labelStyle}>{tr("Solar hour", "太阳时")}</span>
        <span style={{ ...valueStyle, flex: 1 }}>{displayHour(current.solarHour)}</span>
        <button
          type="button"
          style={{
            display: "flex",
            alignItems: "center",
            gap: 3,
            padding: "2px 6px",
            fontSize: 11,
            borderRadius: 4,
            border: "1px solid rgba(255,255,255,0.18)",
            background: playing ? "rgba(255,209,102,0.25)" : "rgba(255,255,255,0.07)",
            color: "#e8edf4",
            cursor: "pointer",
            flexShrink: 0,
          }}
          aria-label={playing ? tr("Pause daylight animation", "暂停日照动画") : tr("Play daylight animation", "播放日照动画")}
          aria-pressed={playing}
          data-testid="sun-study-play"
          disabled={!hasDaylight}
          onClick={() => setPlaying((v) => !v)}
        >
          {playing ? <Pause size={11} /> : <Play size={11} />}
          {playing ? tr("Pause", "暂停") : tr("Play", "播放")}
        </button>
      </div>

      <input
        type="range" style={{ width: "100%", margin: "4px 0 6px" }}
        min={0} max={24} step="any"
        aria-label={tr("Solar hour", "太阳时")} aria-valuetext={displayHour(current.solarHour)}
        data-testid="sun-study-hour" value={current.solarHour}
        onChange={e => { setPlaying(false); update({ solarHour: Number(e.currentTarget.value) }); }}
      />

      <div style={rowStyle}>
        <span style={labelStyle}>{tr("North angle", "北向角")}</span>
        <input
          type="range"
          style={{ flex: 1, minWidth: 0 }}
          min={0}
          max={360}
          step={1}
          aria-label={tr("North angle degrees", "北向角（度）")}
          data-testid="sun-study-north-angle"
          value={current.northAngleDeg}
          onChange={(e) => update({ northAngleDeg: Number(e.currentTarget.value) })}
        />
        <span style={valueStyle}>{Math.round(current.northAngleDeg)}°</span>
      </div>

      <label style={{ ...rowStyle, cursor: "pointer" }}>
        <span style={labelStyle}>{tr("Shadows", "阴影")}</span>
        <input
          type="checkbox"
          aria-label={tr("Shadows", "阴影")}
          data-testid="sun-study-shadows"
          checked={current.shadows}
          onChange={(e) => update({ shadows: e.currentTarget.checked })}
        />
        <span style={{ color: "#c8d2e0" }}>{current.shadows ? tr("On", "开") : tr("Off", "关")}</span>
      </label>

      <svg
        viewBox="0 0 232 92"
        width="100%"
        height="92"
        role="group"
        aria-label={tr("Solar elevation arc and compass", "太阳高度弧与罗盘")}
        data-testid="sun-study-svg"
        style={{ display: "block", marginTop: 2 }}
      >
        {/* Daylight time runs from left to right; elevation is the actual solar altitude. */}
        <line x1="8" y1="78" x2="144" y2="78" stroke="rgba(255,255,255,0.35)" strokeWidth="1" />
        <g role="slider" tabIndex={hasDaylight ? 0 : -1} aria-disabled={!hasDaylight}
          aria-label={tr("Daylight sun position", "日照太阳位置")}
          aria-valuemin={pos.sunriseHour} aria-valuemax={pos.sunsetHour}
          aria-valuenow={pos.sunriseHour + normalized * pos.daylightHours}
          aria-valuetext={inDaylight ? displayHour(current.solarHour) : tr("Sun below horizon", "太阳在地平线下")}
          data-testid="sun-study-daylight"
          style={{ cursor: hasDaylight ? "ew-resize" : "default", touchAction: "none" }}
          onPointerDown={event => {
            if (!hasDaylight || event.button !== 0) return;
            event.preventDefault();
            event.currentTarget.focus();
            event.currentTarget.setPointerCapture(event.pointerId);
            selectDiagramPoint(event);
          }}
          onPointerMove={event => {
            if (event.currentTarget.hasPointerCapture(event.pointerId)) selectDiagramPoint(event);
          }}
          onPointerUp={event => {
            if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
            selectDiagramPoint(event);
            event.currentTarget.releasePointerCapture(event.pointerId);
          }}
          onKeyDown={event => {
            const key = event.key;
            const delta = key === "ArrowLeft" || key === "ArrowDown" ? -0.25 :
              key === "ArrowRight" || key === "ArrowUp" ? 0.25 : 0;
            if (!delta && key !== "Home" && key !== "End") return;
            event.preventDefault();
            chooseDaylight(key === "Home" ? pos.sunriseHour : key === "End" ? pos.sunsetHour :
              pos.sunriseHour + normalized * pos.daylightHours + delta);
          }}>
          <rect x="8" y="8" width="136" height="70" fill="transparent" />
          {hasDaylight && <path d={daylightPath} fill="none" stroke="rgba(255,209,102,0.55)" strokeWidth="1.2" />}
          {inDaylight && <>
            <line x1="76" y1="78" x2={sunX} y2={sunY} stroke="rgba(255,209,102,0.8)" strokeWidth="1.2" />
            <circle cx={sunX} cy={sunY} r="4" fill="#ffd166" stroke="#8a5a00" strokeWidth="0.8" data-testid="sun-study-sun-dot" />
          </>}
          {!hasDaylight && <text x="76" y="47" fill="#9fb0c3" fontSize="9" textAnchor="middle">{tr("Polar night", "极夜")}</text>}
        </g>
        {hasDaylight && <>
          <text x="10" y="90" fill="#9fb0c3" fontSize="8">{polarDay ? "00:00" : displayHour(pos.sunriseHour)}</text>
          <text x="138" y="90" fill="#9fb0c3" fontSize="8" textAnchor="end">{displayHour(pos.sunsetHour)}</text>
        </>}
        {/* Compass: circle, cardinal labels, needle at azimuth+north. */}
        <circle cx="186" cy="46" r="34" fill="rgba(255,255,255,0.04)" stroke="rgba(255,255,255,0.3)" strokeWidth="1" />
        <text x="186" y="20" fill="#9fb0c3" fontSize="9" textAnchor="middle">N</text>
        <text x="186" y="80" fill="#9fb0c3" fontSize="9" textAnchor="middle">S</text>
        <text x="214" y="49" fill="#9fb0c3" fontSize="9" textAnchor="middle">E</text>
        <text x="158" y="49" fill="#9fb0c3" fontSize="9" textAnchor="middle">W</text>
        <g transform={`rotate(${needleDeg} 186 46)`}>
          <line x1="186" y1="46" x2="186" y2="20" stroke="#ffd166" strokeWidth="2" />
          <polygon points="186,16 182,24 190,24" fill="#ffd166" />
        </g>
        <circle cx="186" cy="46" r="2.2" fill="#e8edf4" />
      </svg>

      <div style={{ display: "flex", gap: 8, flexWrap: "wrap", paddingTop: 2 }} data-testid="sun-study-readout">
        <span>
          {tr("Altitude", "高度角")} <strong style={{ color: "#ffd166" }}>{pos.altitudeDeg.toFixed(1)}°</strong>
        </span>
        <span>
          {tr("Azimuth", "方位角")} <strong style={{ color: "#ffd166" }}>{pos.azimuthDeg.toFixed(1)}°</strong>
        </span>
        {polarDay ? <span>{tr("Polar day", "极昼")}</span> : !hasDaylight ? <span>{tr("Polar night", "极夜")}</span> : <>
          <span>{tr("Sunrise", "日出")} {displayHour(pos.sunriseHour)}</span>
          <span>{tr("Sunset", "日落")} {displayHour(pos.sunsetHour)}</span>
        </>}
        <span>
          {tr("Daylight", "日照")} {pos.daylightHours.toFixed(1)}h
        </span>
      </div>
    </div>
  );
}

export default SunStudyPanel;
