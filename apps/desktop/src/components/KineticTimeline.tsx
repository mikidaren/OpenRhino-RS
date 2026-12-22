import { useEffect, useMemo, useRef, useState } from "react";
import type { ChangeEvent } from "react";
import { Pause, Play } from "lucide-react";
import type { BlueprintGraph, NodeInstance } from "../types/blueprint";
import type { AppLanguage } from "../i18n";

/* ------------------------------------------------------------------ */
/* KineticTimeline — compact 28px Rhino-themed architecture timeline */
/* Animates any float slider in the graph (time / angle / open …)    */
/* via requestAnimationFrame and can record the viewport to WebM.    */
/* ------------------------------------------------------------------ */

export interface KineticTimelineProps {
  graph: BlueprintGraph;
  onUpdateSlider: (nodeId: string, value: number) => void;
  open: boolean;
  onToggleOpen: () => void;
  language: AppLanguage;
  hideCollapsedBar?: boolean;
}

const CYCLE_SECONDS = 4; // one full 0 → 1 sweep at 1× speed
const EMIT_HZ = 28; // ~24–30 Hz graph updates while playing

function paramNumber(node: NodeInstance, pinId: string): number | null {
  const v = node.params[pinId];
  if (!v) return null;
  if (v.kind === "Float" || v.kind === "Int") return v.value;
  return null;
}

interface SliderRange {
  min: number;
  max: number;
  value: number;
}

function rangeOf(node: NodeInstance): SliderRange {
  const rawValue = paramNumber(node, "value") ?? 0;
  let min = paramNumber(node, "min") ?? 0;
  if (!Number.isFinite(min)) min = 0;
  // Default bound mirrors BlueprintCanvas (min + 100), except that a
  // normalized 0…1 driver (e.g. `t`) stays 0…1 when no max is stored.
  let max = paramNumber(node, "max") ?? (rawValue >= 0 && rawValue <= 1 ? 1 : min + 100);
  if (!Number.isFinite(max) || max <= min) max = min + (rawValue >= 0 && rawValue <= 1 ? 1 : 100);
  const value = Math.min(max, Math.max(min, Number.isFinite(rawValue) ? rawValue : min));
  return { min, max, value };
}

function fractionOf(range: SliderRange): number {
  const span = range.max - range.min;
  if (!Number.isFinite(span) || span <= 0) return 0;
  return Math.min(1, Math.max(0, (range.value - range.min) / span));
}

/** Inverse of the ping-pong cosine ease `0.5 - 0.5·cos(2π·phase)`. */
function fractionToPhase(fraction: number, pingPong: boolean): number {
  const f = Math.min(1, Math.max(0, fraction));
  if (!pingPong) return f;
  return Math.acos(1 - 2 * f) / (2 * Math.PI);
}

function isSliderNode(node: NodeInstance): boolean {
  return node.kind === "input.float_slider" || node.kind === "input.float";
}

/**
 * Preference score for the default kinetic driver: labels mentioning
 * time / kinetic win, then angle / open, then a standalone `t`.
 */
function driverScore(node: NodeInstance): number {
  const label = (node.label ?? "").trim().toLowerCase();
  if (!label) return 0;
  let score = 0;
  if (label.includes("time")) score = Math.max(score, 100);
  if (label.includes("kinetic")) score = Math.max(score, 90);
  if (label.includes("angle")) score = Math.max(score, 60);
  if (label.includes("open")) score = Math.max(score, 50);
  const tokens = label.split(/[^a-z0-9]+/).filter(Boolean);
  if (tokens.includes("t")) score = Math.max(score, 40);
  else if (label.includes("t")) score = Math.max(score, 10);
  return score;
}

function driverName(node: NodeInstance): string {
  return node.label?.trim() || node.id;
}

function formatValue(value: number): string {
  if (!Number.isFinite(value)) return "—";
  const abs = Math.abs(value);
  if (abs < 10) return value.toFixed(2);
  if (abs < 100) return value.toFixed(1);
  return String(Math.round(value));
}

export function KineticTimeline({ graph, onUpdateSlider, open, onToggleOpen, language, hideCollapsedBar = false }: KineticTimelineProps) {
  const zh = language === "zh-CN";
  const L = {
    kinetic: zh ? "动态建筑" : "Kinetic",
    play: zh ? "播放" : "Play",
    pause: zh ? "暂停" : "Pause",
    pingPong: zh ? "往返" : "Ping-Pong",
    loop: zh ? "循环" : "Loop",
    speed: zh ? "速度" : "Speed",
    parameter: zh ? "参数" : "Parameter",
    rec: zh ? "录制" : "Rec",
    stop: zh ? "停止" : "Stop",
    collapse: zh ? "收起动态建筑时间线" : "Collapse kinetic timeline",
    expand: zh ? "展开动态建筑时间线" : "Expand kinetic timeline",
    noSlider: zh
      ? "蓝图中还没有浮点滑块 — 在蓝图里添加一个 Float Slider 即可驱动动态建筑。"
      : "No float slider in this blueprint yet — add a Float Slider in Blueprint to drive the kinetic timeline.",
    unsupportedRecorder: zh
      ? "当前浏览器不支持 WebM 录制（MediaRecorder）。"
      : "WebM recording is not supported in this browser (MediaRecorder).",
    noCanvas: zh
      ? "找不到视口画布，无法录制 — 请先打开 3D 视口。"
      : "No viewport canvas found — open the 3D viewport before recording.",
    recording: zh ? "正在录制视口…" : "Recording viewport…",
    recorded: zh ? "已下载 tomo3d-kinetic.webm" : "Downloaded tomo3d-kinetic.webm",
    recordFailed: zh ? "录制失败 — 浏览器拒绝了画布捕获。" : "Recording failed — the browser refused canvas capture.",
  };

  const sliders = useMemo(() => (graph?.nodes ?? []).filter(isSliderNode), [graph]);
  const preferred = useMemo(() => {
    let best: NodeInstance | undefined;
    let bestScore = -1;
    for (const node of sliders) {
      const score = driverScore(node);
      if (score > bestScore) {
        bestScore = score;
        best = node;
      }
    }
    return best;
  }, [sliders]);

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const effectiveId =
    selectedId && sliders.some((s) => s.id === selectedId) ? selectedId : (preferred?.id ?? null);
  const selected = sliders.find((s) => s.id === effectiveId) ?? null;
  const range = selected ? rangeOf(selected) : null;

  const [playing, setPlaying] = useState(false);
  const [pingPong, setPingPong] = useState(true);
  const [speed, setSpeed] = useState(1);
  const [recording, setRecording] = useState(false);
  const [recStatus, setRecStatus] = useState<string | null>(null);

  /* Refs so the rAF loop never restarts on graph re-renders. */
  const phaseRef = useRef(0);
  const graphRef = useRef(graph);
  graphRef.current = graph;
  const onUpdateRef = useRef(onUpdateSlider);
  onUpdateRef.current = onUpdateSlider;
  const speedRef = useRef(speed);
  speedRef.current = speed;
  const pingPongRef = useRef(pingPong);
  pingPongRef.current = pingPong;

  const recorderRef = useRef<MediaRecorder | null>(null);
  const chunksRef = useRef<Blob[]>([]);
  const streamRef = useRef<MediaStream | null>(null);

  /* Sync the animation phase to the selected driver's current value. */
  useEffect(() => {
    if (!selected) return;
    phaseRef.current = fractionToPhase(fractionOf(rangeOf(selected)), pingPongRef.current);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [effectiveId]);

  /* Playback: requestAnimationFrame throttled to ~28 Hz graph updates. */
  useEffect(() => {
    if (!playing || !effectiveId) return;
    let raf = 0;
    let last = performance.now();
    let lastEmit = 0;
    const tick = (now: number) => {
      const dt = Math.min(0.1, Math.max(0, (now - last) / 1000));
      last = now;
      const cycleSeconds = CYCLE_SECONDS / Math.max(0.05, speedRef.current);
      phaseRef.current = (phaseRef.current + dt / cycleSeconds) % 1;
      if (now - lastEmit >= 1000 / EMIT_HZ) {
        lastEmit = now;
        const node = (graphRef.current?.nodes ?? []).find((n) => n.id === effectiveId);
        if (node) {
          const r = rangeOf(node);
          const fraction = pingPongRef.current
            ? 0.5 - 0.5 * Math.cos(2 * Math.PI * phaseRef.current)
            : phaseRef.current;
          onUpdateRef.current(effectiveId, r.min + fraction * (r.max - r.min));
        }
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [playing, effectiveId]);

  /* Auto-clear transient recorder status (not while recording). */
  useEffect(() => {
    if (!recStatus || recording) return;
    const t = window.setTimeout(() => setRecStatus(null), 4500);
    return () => window.clearTimeout(t);
  }, [recStatus, recording]);

  /* Stop capturing if the component unmounts mid-recording. */
  useEffect(() => {
    return () => {
      const recorder = recorderRef.current;
      if (recorder && recorder.state !== "inactive") {
        recorder.onstop = null;
        try {
          recorder.stop();
        } catch {
          /* already stopped */
        }
      }
      streamRef.current?.getTracks().forEach((track) => track.stop());
      recorderRef.current = null;
      streamRef.current = null;
    };
  }, []);

  const startPlaybackFromCurrent = () => {
    if (!selected) return;
    phaseRef.current = fractionToPhase(fractionOf(rangeOf(selected)), pingPong);
    setPlaying(true);
  };

  const handleTogglePlay = () => {
    if (!selected) return;
    if (playing) setPlaying(false);
    else startPlaybackFromCurrent();
  };

  const handleToggleMode = () => {
    const next = !pingPong;
    setPingPong(next);
    if (selected) {
      phaseRef.current = fractionToPhase(fractionOf(rangeOf(selected)), next);
    }
  };

  const handleScrub = (e: ChangeEvent<HTMLInputElement>) => {
    if (!selected || !range) return;
    const value = parseFloat(e.target.value);
    if (!Number.isFinite(value)) return;
    phaseRef.current = fractionToPhase(
      (value - range.min) / (range.max - range.min),
      pingPong,
    );
    setPlaying(false);
    onUpdateSlider(selected.id, value);
  };

  const handleSelectTarget = (e: ChangeEvent<HTMLSelectElement>) => {
    const id = e.target.value;
    setSelectedId(id);
    const node = sliders.find((s) => s.id === id);
    if (node) {
      phaseRef.current = fractionToPhase(fractionOf(rangeOf(node)), pingPong);
    }
  };

  const handleSpeed = (e: ChangeEvent<HTMLSelectElement>) => {
    const value = parseFloat(e.target.value);
    if (Number.isFinite(value) && value > 0) setSpeed(value);
  };

  const stopRecording = () => {
    const recorder = recorderRef.current;
    if (recorder && recorder.state !== "inactive") {
      try {
        recorder.stop();
      } catch {
        /* already stopped — onstop still finalizes the download */
      }
    }
  };

  const startRecording = () => {
    if (typeof MediaRecorder === "undefined") {
      setRecStatus(L.unsupportedRecorder);
      return;
    }
    const canvas =
      document.querySelector<HTMLCanvasElement>(".viewport3d canvas") ??
      document.querySelector<HTMLCanvasElement>("canvas");
    if (!canvas || typeof canvas.captureStream !== "function") {
      setRecStatus(L.noCanvas);
      return;
    }
    try {
      const stream = canvas.captureStream(24);
      streamRef.current = stream;
      const mimeType =
        ["video/webm;codecs=vp9", "video/webm;codecs=vp8", "video/webm"].find((candidate) =>
          MediaRecorder.isTypeSupported(candidate),
        ) ?? "";
      const recorder = new MediaRecorder(
        stream,
        mimeType ? { mimeType, videoBitsPerSecond: 8_000_000 } : undefined,
      );
      recorderRef.current = recorder;
      chunksRef.current = [];
      recorder.ondataavailable = (event) => {
        if (event.data && event.data.size > 0) chunksRef.current.push(event.data);
      };
      recorder.onstop = () => {
        const blob = new Blob(chunksRef.current, { type: mimeType || "video/webm" });
        chunksRef.current = [];
        stream.getTracks().forEach((track) => track.stop());
        streamRef.current = null;
        recorderRef.current = null;
        setRecording(false);
        if (blob.size > 0) {
          const url = URL.createObjectURL(blob);
          const a = document.createElement("a");
          a.href = url;
          a.download = "tomo3d-kinetic.webm";
          document.body.appendChild(a);
          a.click();
          a.remove();
          window.setTimeout(() => URL.revokeObjectURL(url), 1000);
          setRecStatus(L.recorded);
        }
      };
      recorder.onerror = () => {
        stream.getTracks().forEach((track) => track.stop());
        streamRef.current = null;
        recorderRef.current = null;
        setRecording(false);
        setRecStatus(L.recordFailed);
      };
      recorder.start(200);
      setRecording(true);
      setRecStatus(L.recording);
      // Capture the motion itself: start animating if currently paused.
      if (!playing) startPlaybackFromCurrent();
    } catch {
      streamRef.current?.getTracks().forEach((track) => track.stop());
      streamRef.current = null;
      recorderRef.current = null;
      setRecording(false);
      setRecStatus(L.recordFailed);
    }
  };

  if (!open) {
    if (hideCollapsedBar) return null;
    return (
      <div className="kinetic-timeline kinetic-timeline--collapsed">
        <button
          type="button"
          className="kinetic-pill"
          onClick={onToggleOpen}
          title={L.expand}
          aria-label={L.expand}
          aria-expanded={false}
        >
          <span className="kinetic-rec-dot" aria-hidden="true" />
          {L.kinetic}
        </button>
      </div>
    );
  }

  const step = range ? (range.max - range.min) / 200 || 0.01 : 0.01;

  return (
    <div className="kinetic-timeline" role="region" aria-label={L.kinetic}>
      <span className="kinetic-timeline__label">
        <span className="kinetic-rec-dot" aria-hidden="true" />
        {L.kinetic}
      </span>

      <button
        type="button"
        className="kinetic-btn kinetic-btn--play"
        onClick={handleTogglePlay}
        disabled={!selected}
        aria-pressed={playing}
        title={playing ? L.pause : L.play}
      >
        {playing ? <Pause size={12} /> : <Play size={12} />}
        <span>{playing ? L.pause : L.play}</span>
      </button>

      <button
        type="button"
        className={`kinetic-btn${pingPong ? " is-active" : ""}`}
        onClick={handleToggleMode}
        disabled={!selected}
        aria-pressed={pingPong}
        title={pingPong ? `${L.pingPong} ⇄` : L.loop}
      >
        <span aria-hidden="true">⇄</span>
        <span>{pingPong ? L.pingPong : L.loop}</span>
      </button>

      <select
        className="kinetic-select kinetic-select--speed"
        value={String(speed)}
        onChange={handleSpeed}
        aria-label={L.speed}
        title={`${L.speed} · ${speed}x`}
      >
        <option value="0.5">0.5x</option>
        <option value="1">1x</option>
        <option value="2">2x</option>
      </select>

      <select
        className="kinetic-select kinetic-select--target"
        value={effectiveId ?? ""}
        onChange={handleSelectTarget}
        disabled={sliders.length === 0}
        aria-label={L.parameter}
        title={L.parameter}
      >
        {sliders.length === 0 && <option value="">{L.parameter}</option>}
        {sliders.map((node) => (
          <option key={node.id} value={node.id}>
            {driverName(node)}
          </option>
        ))}
      </select>

      {selected && range ? (
        <>
          <input
            type="range"
            className="kinetic-scrub"
            min={range.min}
            max={range.max}
            step={step}
            value={range.value}
            onChange={handleScrub}
            aria-label={`${L.kinetic} · ${driverName(selected)}`}
          />
          <span className="kinetic-readout" title={`${range.min} … ${range.max}`}>
            {driverName(selected)} = {formatValue(range.value)}
          </span>
        </>
      ) : (
        <span className="kinetic-empty" title={L.noSlider}>
          {L.noSlider}
        </span>
      )}

      <button
        type="button"
        className={`kinetic-btn kinetic-btn--rec${recording ? " is-recording" : ""}`}
        onClick={recording ? stopRecording : startRecording}
        aria-pressed={recording}
        title={recording ? L.stop : `${L.rec} WebM`}
      >
        <span className="kinetic-rec-dot" aria-hidden="true" />
        <span>{recording ? L.stop : L.rec}</span>
      </button>

      {recStatus && (
        <span className="kinetic-status" role="status">
          {recStatus}
        </span>
      )}

      <button
        type="button"
        className="kinetic-btn kinetic-btn--collapse"
        onClick={onToggleOpen}
        title={L.collapse}
        aria-label={L.collapse}
        aria-expanded={true}
      >
        <span aria-hidden="true">⌄</span>
      </button>
    </div>
  );
}

export default KineticTimeline;
