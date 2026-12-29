import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { leftToolbarCatalogPartA } from "../rhino/leftToolbarCatalogPartA";
import { leftToolbarCatalogPartB } from "../rhino/leftToolbarCatalogPartB";
import { RhinoLeftPalette } from "./RhinoLeftPalette";

const allGroups = [...leftToolbarCatalogPartA, ...leftToolbarCatalogPartB];

function activeSlotsFor(command: string | null): string[] {
  const html = renderToStaticMarkup(
    <RhinoLeftPalette groups={allGroups} activeCommand={command} onRunCommand={() => {}} language="zh-CN" />,
  );
  return [...html.matchAll(/data-slot-id="([^"]+)"[^>]*>[\s\S]*?<button[^>]*class="rhino-sidebar-btn([^"]*)"/g)]
    .filter((m) => m[2].includes("is-active"))
    .map((m) => m[1]);
}

describe("RhinoLeftPalette primary active highlighting", () => {
  it("highlights only points-edit when PointsOn is active, not curve-tools or surface-tools", () => {
    expect(activeSlotsFor("PointsOn")).toEqual(["points-edit"]);
  });

  it("highlights only the group whose primary matches shared flyout commands", () => {
    expect(activeSlotsFor("Extend")).toEqual([]);
    expect(activeSlotsFor("Fillet")).toEqual(["curve-tools"]);
    expect(activeSlotsFor("FilletSrf")).toEqual(["surface-tools"]);
    expect(activeSlotsFor("Rebuild")).toEqual([]);
    expect(activeSlotsFor("ExtractSrf")).toEqual([]);
    expect(activeSlotsFor("Plane")).toEqual(["surface-creation"]);
  });

  it("keeps no primary slot highlighted when activeCommand is null", () => {
    expect(activeSlotsFor(null)).toEqual([]);
  });
});
