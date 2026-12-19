import { expect,it } from "vitest";
import {
  findCommandSpec, loadRhinoCommandCopy, rhinoCommandCopyReady,
} from "../rhino/commands";
import { commandCopyTooltipEvents,formatRhinoCommandTooltip } from "./commandCopyPresentation";

it("keeps cold toolbar labels actionable and fetches descriptions on hover or keyboard focus",async()=>{
  const command=findCommandSpec("Box")!;
  const exact=findCommandSpec("Split",undefined,{authority:"exactV2"})!;
  const fallback=formatRhinoCommandTooltip(command);
  expect(fallback).toMatch(/^Box\b/);
  expect(fallback).not.toContain(" — ");
  expect(formatRhinoCommandTooltip(exact)).toMatch(/selected exact solid/i);
  expect(rhinoCommandCopyReady()).toBe(false);
  commandCopyTooltipEvents.onPointerEnter();
  commandCopyTooltipEvents.onFocus();
  await loadRhinoCommandCopy();
  expect(formatRhinoCommandTooltip(command)).toContain(fallback+" — "+command.summary);
  expect(command.summary).not.toBe("");
});
