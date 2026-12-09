import { useEffect, useRef, useState } from "react";
import { loadRhinoOptions, saveRhinoOptions } from "../rhino/arch";
import type { RhinoOptionsState } from "../types/blueprint";

export function useRhinoOptions() {
  const [rhinoOptions, setRhinoOptions] = useState<RhinoOptionsState>(() => loadRhinoOptions());
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [optionsSection, setOptionsSection] = useState<string | undefined>(undefined);

  const rhinoOptionsRef = useRef(rhinoOptions);
  rhinoOptionsRef.current = rhinoOptions;

  /* ---------------- Rhino Options persistence ---------------- */
  useEffect(() => {
    rhinoOptionsRef.current = rhinoOptions;
    saveRhinoOptions(rhinoOptions);
  }, [rhinoOptions]);

  /* ---------------- Theme sync ---------------- */
  useEffect(() => {
    document.body.classList.toggle(
      "theme-rhino-light",
      rhinoOptions.appearance.theme === "rhino-light",
    );
    return () => document.body.classList.remove("theme-rhino-light");
  }, [rhinoOptions.appearance.theme]);

  return {
    rhinoOptions,
    setRhinoOptions,
    rhinoOptionsRef,
    optionsOpen,
    setOptionsOpen,
    optionsSection,
    setOptionsSection,
  };
}
