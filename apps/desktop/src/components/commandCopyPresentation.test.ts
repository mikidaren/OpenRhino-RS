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
  expect(formatRhinoCommandTooltip(exact)).toBe("Split [SP] — Split selected exact curves or bodies and retain all pieces");
  expect(formatRhinoCommandTooltip(findCommandSpec("TR")!)).toBe("Trim [TR]");
  expect(exact.prompt).toMatch(/targets.+Enter.+cutters or points.+Enter/i);
  expect(exact.prompt).toContain("Point=1000mm,0,0 Normal=1,0,0");
  expect(rhinoCommandCopyReady()).toBe(false);
  commandCopyTooltipEvents.onPointerEnter();
  commandCopyTooltipEvents.onFocus();
  await loadRhinoCommandCopy();
  expect(formatRhinoCommandTooltip(command)).toContain(fallback+" — "+command.summary);
  expect(command.summary).not.toBe("");
});
