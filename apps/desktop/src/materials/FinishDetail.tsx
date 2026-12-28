import { useSyncExternalStore } from "react";
import { finishGain, tuneFinish, watchFinishDetail } from "./detailSettings";
import { textures, type FinishTexture } from "./textures";

export function FinishDetail({ id, zh }: { id: string; zh: boolean }) {
  const tile = textures.find((t) => t.id === id);
  return tile ? <DetailControls tile={tile} zh={zh} /> : null;
}

function DetailControls({ tile, zh }: { tile: FinishTexture; zh: boolean }) {
  const gain = finishGain(tile);
  const normal = useSyncExternalStore(
    watchFinishDetail,
    () => gain.x,
    () => 1,
  );
  const variation = useSyncExternalStore(
    watchFinishDetail,
    () => gain.y,
    () => 1,
  );
  const slider = (label: string, value: number, update: (v: number) => void) => (
    <label>
      {label}
      <input
        aria-label={label}
        type="range"
        min="0"
        max="200"
        step="1"
        value={Math.round(value * 100)}
        onChange={(e) => update(e.currentTarget.valueAsNumber / 100)}
      />
      <output>{Math.round(value * 100)}%</output>
    </label>
  );
  return (
    <details className="fl-detail">
      <summary>{zh ? "建模视图 · 表面细节" : "Model view · Surface detail"}</summary>
      <div>
        <span>
          {zh ? tile.zh : tile.name} · {zh ? "本机同款" : "Local preset"}
        </span>
        <button type="button" onClick={() => tuneFinish(tile, 1, 1)}>
          {zh ? "复位" : "Reset"}
        </button>
      </div>
      {slider(zh ? "法线强度" : "Normal strength", normal, (v) => tuneFinish(tile, v, variation))}
      {slider(zh ? "粗糙度扰动" : "Roughness variation", variation, (v) => tuneFinish(tile, normal, v))}
    </details>
  );
}
