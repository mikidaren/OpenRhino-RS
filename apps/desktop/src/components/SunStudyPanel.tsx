import { useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { Pause, Play, Sun, X } from "lucide-react";
import {
  DEFAULT_SUN_STUDY_STATE,
  SUN_SITE_PRESETS,
  createSunStudyState,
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
  width: 252,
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
    if (!controlled) setInternalState(next);
    onChange?.(next);
    onStateChange?.(next);
  };

  const [playing, setPlaying] = useState(false);
  useEffect(() => {
    if (!playing || open === false) return undefined;
    const id = window.setInterval(() => {
      const hour = currentRef.current.solarHour + 0.25;
      update({ solarHour: hour > 20 ? 5 : hour });
    }, 140);
    return () => window.clearInterval(id);
    // `update` reads the latest state through currentRef; re-subscribing is
    // only needed when play/pause flips.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playing, open]);

  if (open === false) return null;

  const pos = solarPositionForState(current);
  const altClamped = Math.min(90, Math.max(0, pos.altitudeDeg));
  // Elevation arc geometry (left half of the SVG).
  const sunX = 14 + ((current.solarHour - 5) / 15) * 124;
  const sunY = 78 - (altClamped / 90) * 58;
  // Compass needle (right circle): geographic azimuth + north rotation.
  const needleDeg = (((pos.azimuthDeg + current.northAngleDeg) % 360) + 360) % 360;

  const dayOptions = Array.from({ length: daysInMonth(current.month) }, (_, i) => i + 1);
  const cityValue = SUN_SITE_PRESETS.some((p) => p.name === current.city) ? current.city : "__custom__";

  return (
    <div
      style={panelStyle}
      data-testid="sun-study-panel"
      role="group"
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
            if (preset) update({ city: preset.name, latitudeDeg: preset.latitudeDeg });
          }}
        >
          <option value="__custom__">{tr("Custom latitude", "自定义纬度")}</option>
          {SUN_SITE_PRESETS.map((p) => (
            <option key={p.name} value={p.name}>
              {lang === "zh-CN" ? p.nameZh : p.name} ({p.latitudeDeg.toFixed(2)}°)
            </option>
          ))}
        </select>
      </div>

      <div style={rowStyle}>
        <span style={labelStyle}>{tr("Latitude", "纬度")}</span>
        <input
          type="range"
          style={{ flex: 1, minWidth: 0 }}
          min={-66}
          max={66}
          step={0.1}
          aria-label={tr("Latitude degrees", "纬度（度）")}
          data-testid="sun-study-latitude"
          value={current.latitudeDeg}
          onChange={(e) => update({ latitudeDeg: Number(e.currentTarget.value), city: "" })}
        />
        <span style={valueStyle}>{current.latitudeDeg.toFixed(1)}°</span>
      </div>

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
        <input
          type="range"
          style={{ flex: 1, minWidth: 0 }}
          min={5}
          max={20}
          step={0.25}
          aria-label={tr("Solar hour", "太阳时")}
          data-testid="sun-study-hour"
          value={current.solarHour}
          onChange={(e) => update({ solarHour: Number(e.currentTarget.value) })}
        />
        <span style={valueStyle}>{formatSolarTime(current.solarHour)}</span>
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
          onClick={() => setPlaying((v) => !v)}
        >
          {playing ? <Pause size={11} /> : <Play size={11} />}
          {playing ? tr("Pause", "暂停") : tr("Play", "播放")}
        </button>
      </div>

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
        role="img"
        aria-label={tr("Solar elevation arc and compass", "太阳高度弧与罗盘")}
        data-testid="sun-study-svg"
        style={{ display: "block", marginTop: 2 }}
      >
        {/* Elevation arc: horizon + semicircle path + sun dot + ray. */}
        <path d="M 14 78 A 62 62 0 0 1 138 78" fill="none" stroke="rgba(255,209,102,0.55)" strokeWidth="1.2" />
        <line x1="8" y1="78" x2="144" y2="78" stroke="rgba(255,255,255,0.35)" strokeWidth="1" />
        <line x1="76" y1="78" x2={sunX} y2={sunY} stroke="rgba(255,209,102,0.8)" strokeWidth="1.2" />
        <circle cx={sunX} cy={sunY} r="4" fill="#ffd166" stroke="#8a5a00" strokeWidth="0.8" />
        <text x="10" y="90" fill="#9fb0c3" fontSize="8">{tr("Sunrise", "日出")} {formatSolarTime(pos.sunriseHour)}</text>
        <text x="100" y="90" fill="#9fb0c3" fontSize="8">{tr("Sunset", "日落")} {formatSolarTime(pos.sunsetHour)}</text>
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
        <span>
          {tr("Sunrise", "日出")} {formatSolarTime(pos.sunriseHour)}
        </span>
        <span>
          {tr("Sunset", "日落")} {formatSolarTime(pos.sunsetHour)}
        </span>
        <span>
          {tr("Daylight", "日照")} {pos.daylightHours.toFixed(1)}h
        </span>
      </div>
    </div>
  );
}

export default SunStudyPanel;
