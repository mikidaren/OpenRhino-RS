type Field = { code: number; value: string };
type Group = { name: string; tokens: Field[] };

const SAMPLE_LIMIT = 4;
const numberText = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/;
const numeric = (s: string) => numberText.test(s) && Number.isFinite(Number(s));
const clip = (s: string) => s.length <= 48 ? s : s.slice(0, 47) + "…";

// Only the exclusive-picture (32) and text-location (128) flags apply to types 0/1.
export function dimensionKind(raw: string) {
  const type = Number(raw);
  if (!/^\d+$/.test(raw) || type > 161 || (type & ~(32 | 128 | 1))) return null;
  return (type & 1) ? "aligned" : "linear";
}

export function dimensionMeasurement(value: string | null) {
  return value === null ? "missing" : numeric(value) && Number(value) >= 0 ? "declared" : "invalid";
}

export function dimensionTextMode(text: string) {
  return text === " " ? "suppressed" : text === "" || text === "<>" ? "default" : "override";
}

/** Top-level DXF source evidence only. No block expansion, DIMSTYLE evaluation or scene geometry. */
export function dimensionNotices(groups: Group[], unit: string, decode: (s: string) => string): string[] {
  const overrides: string[] = [], ordinary: string[] = [];
  let linear = 0, aligned = 0, skipped = 0, overrideCount = 0;
  const suffix = unit === "Unitless" ? "（单位未定）" : " " + (unit === "Millimeters" ? "mm" : unit);

  for (const { name, tokens } of groups) {
    if (name !== "DIMENSION") continue;
    const field = (code: number) => tokens.find(t => t.code === code)?.value ?? "";
    const kind = dimensionKind(field(70));
    if (!kind) { skipped++; continue; }
    const isAligned = kind === "aligned";
    if (isAligned) aligned++; else linear++;
    const text = field(1);
    const mode = dimensionTextMode(text);
    const hidden = mode === "suppressed";
    const override = mode === "override";
    if (override) overrideCount++;
    const samples = override ? overrides : ordinary;
    if (samples.length === SAMPLE_LIMIT) continue;

    // Group 42 is optional. Never fill it from the override or a WCS chord.
    const value = field(42);
    const measurement = !value ? "未提供" : dimensionMeasurement(value) === "declared" ? clip(value) + suffix : "无效";
    const label = hidden ? "隐藏" : override ? "覆盖「" + clip(decode(text)) + "」" : "默认";
    const point = (code: number) => {
      const coords = [field(code), field(code+10)];
      if (field(code+20)) coords.push(field(code+20));
      return coords.every(numeric) ? "(" + coords.map(clip).join(",") + ")" : "?";
    };
    const source = clip(decode(field(8) || "0")) + " #" + clip(field(5) || "?");
    samples.push(`${source} ${isAligned ? "对齐" : "线性"} · [42] 文件值 ${measurement} · [1] 文字${label} · [13/14] WCS ${point(13)} → ${point(14)}`);
  }
  if (!linear && !aligned && !skipped) return [];
  const rows = [...overrides, ...ordinary].slice(0, SAMPLE_LIMIT);
  const more = linear + aligned - rows.length;
  return [
    `顶层 DIMENSION 只读，不导入，未复测：线性 ${linear}、对齐 ${aligned}（文字覆盖 ${overrideCount}）。` +
    (more ? `优先列出覆盖，另 ${more} 条未展示。` : "") +
    (skipped ? `其他或缺失类型跳过 ${skipped} 条。` : ""),
    ...rows,
  ];
}
