import { useState } from "react";
import type { AppLanguage } from "../i18n/index";
import { setViewportInteractionProfile, useViewportInteractionProfile } from "../rhino/interactionPreference";

export function ViewportProfileSwitch({ language }: { language: AppLanguage }) {
  const current = useViewportInteractionProfile();
  const [notSaved, setNotSaved] = useState(false);
  const zh = language === "zh-CN";
  const label = zh ? "操作习惯" : "Controls";
  return (
    <label className="viewport-profile-switch" title={zh ? "切换 Rhino / SketchUp 操作习惯，不改动模型" : "Switch Rhino / SketchUp controls without changing the model"}>
      <span>{label}</span>
      <select aria-label={label} value={current}
        onChange={event => setNotSaved(!setViewportInteractionProfile(event.currentTarget.value === "sketchup" ? "sketchup" : "rhino"))}>
        <option value="rhino">Rhino</option>
        <option value="sketchup">SketchUp</option>
      </select>
      {notSaved && <span role="status" title={zh ? "仅本次有效" : "Session only"}>*</span>}
    </label>
  );
}
