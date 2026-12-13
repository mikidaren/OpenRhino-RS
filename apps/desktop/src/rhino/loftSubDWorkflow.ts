// Interaction contract only. A geometry adapter must reject unsupported settings,
// build the preview off-scene and attest that the exact current draft was rendered.
export type LoftProfile = Readonly<{
  id: string;
  closed: boolean;
  // Original curve parameter domain normalized to [0,1); zero is always a seam.
  knots?: readonly number[];
}>;
type Section = LoftProfile & Readonly<{ seam: number; flipped: boolean }>;
export type LoftOptions = Readonly<{
  corners: boolean;
  creases: boolean;
  closed: boolean; // Wrap loft direction, not individual sections or end caps.
  shapeSegments: number | null;
  divisions: number;
}>;
export type LoftDraft = Readonly<{
  sections: readonly Section[];
  options: LoftOptions;
  snapToKnots: boolean;
}>;
export type LoftSession = Readonly<{
  stage: "select" | "seams" | "preview" | "confirmed" | "cancelled";
  draft: LoftDraft;
  ready: boolean;
}>;
export type LoftAction =
  | { type: "pick"; profile: LoftProfile }
  | { type: "remove" | "flip"; id: string }
  | { type: "seam"; id: string; parameter: number }
  | { type: "snap"; enabled: boolean }
  | { type: "options"; patch: Partial<LoftOptions> }
  | { type: "rendered"; draft: LoftDraft }
  | { type: "enter" | "backToSeams" | "natural" | "cancel" | "invalidate" };

export function beginLoftSubD(): LoftSession {
  return { stage: "select", ready: false, draft: {
    sections: [], snapToKnots: true,
    options: { corners: false, creases: false, closed: false, shapeSegments: null, divisions: 1 },
  } };
}

function snap(section: Section, t: number) {
  const distance = (x: number) => Math.min(Math.abs(x - t), 1 - Math.abs(x - t));
  return (section.knots ?? []).reduce((best, k) => distance(k) < distance(best) ? k : best, 0);
}

export function reduceLoftSubD(state: LoftSession, action: LoftAction): LoftSession {
  const { stage, draft } = state;
  const { sections, snapToKnots } = draft;
  if (stage === "cancelled" || stage === "confirmed") return state;
  const edit = (patch: Partial<LoftDraft>) => ({ ...state, ready: false, draft: { ...draft, ...patch } });
  switch (action.type) {
    case "cancel": return { ...beginLoftSubD(), stage: "cancelled" };
    case "backToSeams":
      // Change draft identity to invalidate a render from the previous preview.
      return stage === "preview" && sections[0]?.closed
        ? { ...edit({}), stage: "seams" } : state;
    case "enter":
      if (stage === "select") return sections.length < 2 ? state :
        { ...state, stage: sections[0].closed ? "seams" : "preview" };
      if (stage === "seams") return { ...state, stage: "preview" };
      return state.ready ? { ...state, stage: "confirmed" } : state;
    case "pick": {
      const p = action.profile;
      if (stage !== "select" || !p.id || sections.some(s => s.id === p.id || s.closed !== p.closed)
        || p.knots?.some(t => !Number.isFinite(t) || t < 0 || t > 1)) return state;
      return edit({ sections: [...sections, { ...p, knots: p.knots?.slice(), flipped: false, seam: 0 }] });
    }
    case "remove":
      return stage === "select" ? edit({ sections: sections.filter(s => s.id !== action.id) }) : state;
    case "flip":
      return sections.some(s => s.id === action.id)
        ? edit({ sections: sections.map(s => s.id === action.id ? { ...s, flipped: !s.flipped } : s) }) : state;
    case "natural":
      return stage === "seams" ? edit({ sections: sections.map(s => ({ ...s, seam: 0 })) }) : state;
    case "snap":
      return stage === "seams" ? edit({ snapToKnots: action.enabled,
        sections: action.enabled ? sections.map(s => ({ ...s, seam: snap(s, s.seam) })) : sections }) : state;
    case "seam": {
      const t = action.parameter === 1 ? 0 : action.parameter;
      if (stage !== "seams" || !Number.isFinite(t) || t < 0 || t >= 1) return state;
      return edit({ sections: sections.map(s => s.id === action.id
        ? { ...s, seam: snapToKnots ? snap(s, t) : t } : s) });
    }
    case "options": {
      if (stage !== "preview") return state;
      const options = { ...draft.options, ...action.patch };
      const { corners, closed, divisions, shapeSegments } = options;
      if ((corners && sections[0].closed) || (closed && sections.length < 3)
        || !Number.isSafeInteger(divisions) || divisions < 1
        || (shapeSegments !== null && (!Number.isSafeInteger(shapeSegments)
          || shapeSegments < (sections[0].closed ? 3 : 1)))) return state;
      return edit({ options });
    }
    case "invalidate": return stage === "preview" ? edit({}) : state;
    case "rendered":
      return stage === "preview" && action.draft === draft ? { ...state, ready: true } : state;
  }
}
