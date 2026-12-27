import { describe, expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";
import { allocateCadIds } from "../cad/allocateCadIds";
import { expandSelectionForGroupsAndBlocks, resolveDoubleClickTarget } from "../rhino/groupEdit";

describe("CAD block, group, hatch, curve, and text import + selection", () => {
  it("imports and preserves selectable groups, blocks, hatches (including inside blocks), lines, and text", () => {
    const dxf = [
      0, "SECTION", 2, "HEADER", 9, "$INSUNITS", 70, 6, 0, "ENDSEC",
      0, "SECTION", 2, "BLOCKS",
      0, "BLOCK", 2, "DOOR", 10, 0, 20, 0,
      0, "LINE", 8, "0", 10, 0, 20, 0, 11, 1, 21, 0,
      0, "HATCH", 100, "AcDbEntity", 8, "0", 100, "AcDbHatch",
      10, 0, 20, 0, 30, 0, 210, 0, 220, 0, 230, 1,
      2, "SOLID", 70, 1, 71, 1, 91, 1,
      92, 3, 72, 0, 73, 1, 93, 4,
      10, 0, 20, 0, 10, 1, 20, 0, 10, 1, 20, 0.2, 10, 0, 20, 0.2,
      97, 0, 75, 1, 76, 1,
      0, "ENDBLK",
      0, "ENDSEC",
      0, "SECTION", 2, "ENTITIES",
      0, "LINE", 5, "A1", 8, "WALL", 10, 0, 20, 0, 11, 6, 21, 0,
      0, "LINE", 5, "A2", 8, "WALL", 10, 6, 20, 0, 11, 6, 21, 4,
      0, "INSERT", 5, "B1", 8, "DOOR_L", 2, "DOOR", 10, 2, 20, 0, 41, 1, 42, 1, 50, 90,
      0, "TEXT", 5, "T1", 8, "ANNO", 10, 1, 20, 2, 40, 0.5, 1, "Room 101",
      0, "HATCH", 5, "H1", 8, "FILL", 100, "AcDbEntity", 100, "AcDbHatch",
      10, 0, 20, 0, 30, 0, 210, 0, 220, 0, 230, 1,
      2, "ANSI31", 70, 0, 71, 1, 91, 1,
      92, 3, 72, 0, 73, 1, 93, 4,
      10, 0, 20, 0, 10, 6, 20, 0, 10, 6, 20, 4, 10, 0, 20, 4,
      97, 0, 75, 0, 76, 1,
      0, "ENDSEC",
      0, "SECTION", 2, "OBJECTS",
      0, "DICTIONARY", 5, "D1", 3, "WallGroup", 350, "G1",
      0, "GROUP", 5, "G1", 300, "WallGroup", 340, "A1", 340, "A2",
      0, "ENDSEC",
      0, "EOF", "",
    ].join("\n");

    const parsed = parseDxfText(dxf);
    expect(parsed.groups).toEqual([{ name: "WallGroup", entityIndices: [0, 1] }]);

    const rawScene = cadDocumentToScene(parsed);
    const scene = allocateCadIds(rawScene, ["cad-crv-00001"]);

    // Curves (2 wall lines + 1 door line), meshes (1 hatch in block + 1 pattern hatch), annotations (1 text).
    expect(scene.curves.length).toBe(3);
    expect(scene.meshes.length).toBe(2);
    expect(scene.annotations.length).toBe(1);

    // Block instance preserves door line + hatch mesh.
    expect(scene.importedBlockInstances).toHaveLength(1);
    expect(scene.importedBlockInstances![0].blockName).toBe("DOOR");
    expect(scene.importedBlockInstances![0].objectIds).toHaveLength(2);

    // Group preserves both wall lines.
    expect(scene.importedGroups).toHaveLength(1);
    expect(scene.importedGroups![0].name).toBe("WallGroup");
    expect(scene.importedGroups![0].ids).toHaveLength(2);

    // Clicking one wall line expands to the full group.
    const wallPick = expandSelectionForGroupsAndBlocks(
      [scene.importedGroups![0].ids[0]],
      scene.importedGroups!,
      scene.importedBlockInstances!,
      null,
    );
    expect(wallPick.sort()).toEqual([...scene.importedGroups![0].ids].sort());

    // Clicking one door member expands to the full block instance.
    const blockPick = expandSelectionForGroupsAndBlocks(
      [scene.importedBlockInstances![0].objectIds[0]],
      scene.importedGroups!,
      scene.importedBlockInstances!,
      null,
    );
    expect(blockPick.sort()).toEqual([...scene.importedBlockInstances![0].objectIds].sort());

    // Double-clicking enters edit mode for the group/block.
    expect(resolveDoubleClickTarget(
      scene.importedGroups![0].ids[0],
      scene.importedGroups!,
      scene.importedBlockInstances!,
      null,
    )?.kind).toBe("group");
    expect(resolveDoubleClickTarget(
      scene.importedBlockInstances![0].objectIds[0],
      scene.importedGroups!,
      scene.importedBlockInstances!,
      null,
    )?.kind).toBe("block");
  });
});
