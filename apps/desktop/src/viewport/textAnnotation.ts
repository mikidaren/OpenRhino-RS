import type { CPlaneState } from "./cplane";
import { isCPlaneState, normalizeCPlane } from "./cplane";
import type { Vec3 } from "../types/blueprint";

export interface TextAnnotationStyle {
  font: string;
  bold: boolean;
  italic: boolean;
  horizontal: "left" | "center" | "right";
  vertical: "top" | "middle" | "bottom";
}
export interface TextAnnotationContent {
  value: string;
  height: number;
  textStyle?: TextAnnotationStyle;
  plane?: CPlaneState;
}
export interface TextAnnotationPreview extends TextAnnotationContent { insertion: Vec3 }

export const DEFAULT_TEXT_STYLE: TextAnnotationStyle = {
  font: "Arial", bold: false, italic: false, horizontal: "left", vertical: "top",
};

export function normalizeTextStyle(value?: Partial<TextAnnotationStyle>): TextAnnotationStyle {
  return {
    font: typeof value?.font === "string" && value.font.trim() ? value.font.trim() : DEFAULT_TEXT_STYLE.font,
    bold: value?.bold === true, italic: value?.italic === true,
    horizontal: value?.horizontal === "center" || value?.horizontal === "right" ? value.horizontal : "left",
    vertical: value?.vertical === "middle" || value?.vertical === "bottom" ? value.vertical : "top",
  };
}

export function textPlacementOptions(content: TextAnnotationContent): Record<string, string> {
  return { Text: content.value, __TextContent: JSON.stringify(content) };
}

/** The prepared dialog is an options receipt, not a second document object. */
export function textPlacementContent(options: Record<string, string>): TextAnnotationContent | undefined {
  try {
    const raw = JSON.parse(options.__TextContent ?? "null") as TextAnnotationContent | null;
    if (!raw || typeof raw.value !== "string" || !(raw.height > 0) || !Number.isFinite(raw.height)) return;
    return { value: options.Text ?? raw.value, height: raw.height, textStyle: normalizeTextStyle(raw.textStyle),
      ...(isCPlaneState(raw.plane) ? { plane: normalizeCPlane(raw.plane) } : {}) };
  } catch { return; }
}