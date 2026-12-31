import { describe, expect, it } from "vitest";
import { dispatchCommandLineWithFocus,dispatchInteractiveCommandDraft,exactArgumentDraftHint, shouldSeparateExactArgumentDraft } from "./CommandBar";

const exact = { authority: "exactV2" } as const;
const ordinary = { authority: "ordinary" } as const;

describe("Space in exact command argument drafts", () => {
  it.each([
    "Circle Radius=5", "l From=0,0,0", "Split Point=1m,0,0", "Rotate Angle=90", "Rotate3D Angle=90",
    "Scale Factor=2", "Scale1D Center=0,0,0", "Mirror Point=0,0,0", "Offset2D Distance=5mm",
    "CutOpening Angle=.3,.8", "JoinCurves Closed=true", "ChangeDegree Degree=4",
    "Scale3D Factors=1,2,3", "ScaleNU", "NurbsCurve Degree=2",
    "PushPull", "OffsetFace", "MoveEdge", "CutOpening",
  ])("adds a separator for %s only while the exact owner handles input", draft => {
    expect(shouldSeparateExactArgumentDraft(draft, exact)).toBe(true);
    expect(shouldSeparateExactArgumentDraft(draft, ordinary)).toBe(false);
    expect(shouldSeparateExactArgumentDraft(draft)).toBe(false);
    expect(shouldSeparateExactArgumentDraft(draft, exact, undefined, true)).toBe(false);
  });

  it.each([
    "sc1", "Scale1D", "Scale2D", "Scale", "Rotate", "_Rotate3D", "Mirror", "Copy",
    "JoinCurves", "ChangeDegree", "Line", "Polyline", "Rectangle", "Circle", "Arc", "NurbsCurve", "ExtrudeCrv", "Offset", "Split", "ExportSTEP",
  ])("keeps Rhino Space-to-run on bare interactive command %s", draft => {
    expect(shouldSeparateExactArgumentDraft(draft, exact)).toBe(false);
  });

  it("honors built-in and custom aliases, including a leading macro escape", () => {
    expect(shouldSeparateExactArgumentDraft("!_RO Angle=90", exact)).toBe(true);
    expect(shouldSeparateExactArgumentDraft("RQ Angle=90", exact, { RQ: "RotAlias", RotAlias: "Rotate3D" })).toBe(true);
    expect(shouldSeparateExactArgumentDraft("RQ Angle=90", exact, { RQ: "Move" })).toBe(false);
    expect(shouldSeparateExactArgumentDraft("Rotate", exact, { Rotate: "Move" })).toBe(false);
  });

  it.each(["", "Move", "Box", "Undo", "BooleanUnion", "Loft {}", "_Move; _Scale", "Scale Factor=2; Undo"])(
    "leaves existing command/interactive/macro handling in charge of %s",
    draft => expect(shouldSeparateExactArgumentDraft(draft, exact)).toBe(false),
  );
});


describe("exact toolbar drafts show parameter instructions before submission", () => {
  it.each([
    ["Polyline", "Points=x,y,z|x,y,z"], ["Rectangle", "Width= Height="],
    ["Circle", "Radius="], ["Arc", "Start=degrees"], ["NurbsCurve", "Controls=x,y,z,w"],
  ])("shows the exact %s grammar only on the exact draft route", (name, grammar) => {
    expect(exactArgumentDraftHint(name+" ",exact)).toContain(grammar);
    expect(exactArgumentDraftHint(name+" ",ordinary)).toBeUndefined();
    expect(exactArgumentDraftHint(name+" ",exact,undefined,true)).toBeUndefined();
    expect(exactArgumentDraftHint(name,exact)).toBeUndefined();
  });
});

it("ordinary commands prepare input focus before dispatch and keep it if the command doesn't transfer focus",()=>{
  const events:string[]=[];let focus="other";
  dispatchCommandLineWithFocus("ZoomExtents",()=>{events.push("input");focus="input";},raw=>{events.push(raw);});
  expect(events).toEqual(["input","ZoomExtents"]);expect(focus).toBe("input");
});


it.each([
  ["!_Line", ["cancel", "command:_Line"]],
  ["  ! Move ", ["cancel", "command:Move"]],
  ["2,3,4", ["step:2,3,4"]],
  ["Undo", ["step:Undo"]],
  ["", ["step:"]],
])("dispatches the interactive draft %j through the shared confirmation route", (draft, expected) => {
  const events:string[]=[];
  dispatchInteractiveCommandDraft(draft,()=>events.push("cancel"),raw=>events.push("command:"+raw),raw=>events.push("step:"+raw));
  expect(events).toEqual(expected);
});
