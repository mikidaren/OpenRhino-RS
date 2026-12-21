import { describe, expect, it } from "vitest";
import { RIBBON_GROUPS, RIBBON_TABS, SIDEBAR_SLOTS } from "../rhino/toolbarConfig";
import { RHINO_COMMAND_CATALOG } from "../rhino/commands";

// Spec name: RHINO_COMMANDS in commands.ts (exported as RHINO_COMMAND_CATALOG).
const RHINO_COMMANDS = RHINO_COMMAND_CATALOG;

const EXPECTED_TABS = [
  "Standard", "CPlane", "SetView", "Display", "Selection", "ViewportLayout",
  "Visibility", "Transform", "Curve", "Surface", "Solid", "SubD", "Mesh", "Render", "Drafting",
] as const;

function resolvableNames(): Set<string> {
  const names = new Set<string>();
  for (const cmd of RHINO_COMMANDS) {
    names.add(cmd.name.toLowerCase());
    for (const alias of cmd.aliases) names.add(alias.toLowerCase());
  }
  return names;
}

describe("Rhino 9 ribbon parity (15 tabs, zero dead buttons)", () => {
  it("all 15 authentic Rhino 9 ribbon tabs exist, in order", () => {
    expect(RIBBON_TABS.map((tab) => tab.id)).toEqual([...EXPECTED_TABS]);
    expect(RIBBON_TABS).toHaveLength(15);
    expect(RIBBON_TABS.map((tab) => tab.id)).not.toContain("FreeCAD");
  });

  it("every tab has a non-empty ribbon group set", () => {
    for (const tab of EXPECTED_TABS) {
      const groups = RIBBON_GROUPS[tab];
      expect(groups, `RIBBON_GROUPS.${tab}`).toBeDefined();
      expect(groups.length, `RIBBON_GROUPS.${tab} group count`).toBeGreaterThan(0);
      for (const group of groups) {
        expect(group.commands.length, `${tab} / ${group.label} command count`).toBeGreaterThan(0);
      }
    }
    expect(Object.keys(RIBBON_GROUPS).sort()).toEqual([...EXPECTED_TABS].sort());
  });

  it("EVERY command in RIBBON_GROUPS resolves in RHINO_COMMANDS", () => {
    const known = resolvableNames();
    const dead: string[] = [];
    for (const tab of EXPECTED_TABS) {
      for (const group of RIBBON_GROUPS[tab]) {
        for (const name of group.commands) {
          if (!known.has(name.toLowerCase())) dead.push(`${tab} / ${group.label}: ${name}`);
        }
      }
    }
    expect(dead).toEqual([]);
  });

  it("EVERY primary and flyout command in SIDEBAR_SLOTS resolves in RHINO_COMMANDS", () => {
    const known = resolvableNames();
    const dead: string[] = [];
    for (const slot of SIDEBAR_SLOTS) {
      if (!known.has(slot.primary.toLowerCase())) dead.push(`${slot.id} primary: ${slot.primary}`);
      for (const name of slot.subcommands) {
        if (!known.has(name.toLowerCase())) dead.push(`${slot.id}: ${name}`);
      }
    }
    expect(dead).toEqual([]);
  });
});
