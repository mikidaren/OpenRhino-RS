/** Never guess a ratio from catalog defaults or clamp a malformed command. */
export function insetRatio(raw:string):number|null {
  const match=/^(?:ratio\s*=\s*)?([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)$/i.exec(raw.trim());
  if(!match) return null;
  const value=Number(match[1]);
  return Number.isFinite(value) && value>=0.01 && value<=0.9 ? value : null;
}
