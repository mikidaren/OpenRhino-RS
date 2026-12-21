import { useEffect,useState } from "react";
import type { AppLanguage } from "../i18n";
import { BUILT_IN_LAYER_STATE_NAMES, type SavedLayerState } from "../rhino/layerStates";

export interface RhinoLayerStatePanelProps {
  language: AppLanguage;
  documentSession?: object;
  states: readonly SavedLayerState[];
  onSave: (name: string) => void;
  onRestore: (name: string) => void;
  onDelete: (name: string) => void;
}

export function RhinoLayerStatePanel({language, documentSession, states, onSave, onRestore, onDelete}: RhinoLayerStatePanelProps) {
  const zh = language === "zh-CN";
  const [name, setName] = useState("");
  useEffect(() => setName(""), [documentSession]);
  const saved = (preset: string) => states.some(state => state.name.toLowerCase() === preset.toLowerCase());

  return (
    <section aria-label={zh ? "图层状态" : "Layer States"} style={{ display: "grid", gap: 6 }}>
      <form onSubmit={event => {
        event.preventDefault();
        const trimmed = name.trim();
        if (!trimmed) return;
        onSave(trimmed);
        setName("");
      }} style={{ display: "flex", gap: 4 }}>
        <input value={name} onChange={event => setName(event.target.value)}
          aria-label={zh ? "图层状态名称" : "Layer state name"}
          placeholder={zh ? "状态名称…" : "State name…"} style={{ minWidth: 0, flex: 1 }} />
        <button type="submit" disabled={!name.trim()}>{zh ? "保存状态" : "Save State"}</button>
      </form>
      {states.length === 0 && <p>{zh ? "没有已保存的图层状态" : "No saved states"}</p>}
      {states.map(state => (
        <div key={state.name} style={{ display: "flex", gap: 4, justifyContent: "space-between" }}>
          <button type="button" onClick={() => onRestore(state.name)}
            aria-label={`${zh ? "恢复图层状态" : "Restore layer state"} ${state.name}`}>{state.name}</button>
          <button type="button" onClick={() => onDelete(state.name)}
            aria-label={`${zh ? "删除图层状态" : "Delete layer state"} ${state.name}`}>×</button>
        </div>
      ))}
      <div aria-label={zh ? "预设" : "Presets"} style={{ display: "flex", flexWrap: "wrap", gap: 4 }}>
        {BUILT_IN_LAYER_STATE_NAMES.filter(preset => !saved(preset)).map(preset => (
          <button key={preset} type="button" onClick={() => onRestore(preset)}
            aria-label={`${zh ? "恢复图层预设" : "Restore layer preset"} ${preset}`}>{preset}</button>
        ))}
      </div>
    </section>
  );
}
