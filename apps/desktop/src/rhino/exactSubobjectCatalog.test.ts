import {describe,expect,it} from "vitest";
import {
  findCommandSpec,resolveCommandInput,RHINO_COMMAND_CATALOG,rhinoCommandCatalog,suggestCommands,
} from "./commands";

const exact={authority:"exactV2"} as const;
describe("authority-aware exact subobject catalog",()=>{
  it("exposes OffsetFace only in the active exact authority, not default lists, search or ordinary aliases",()=>{
    expect(RHINO_COMMAND_CATALOG.some(c=>c.name==="OffsetFace")).toBe(false);
    expect(rhinoCommandCatalog().some(c=>c.name==="OffsetFace")).toBe(false);
    expect(resolveCommandInput("OffsetFace Distance=250mm")).toBeNull();
    expect(findCommandSpec("of",{of:"OffsetFace"})).toBeNull();
    expect(suggestCommands("offset",30,{of:"OffsetFace"}).some(c=>c.name==="OffsetFace")).toBe(false);
    expect(rhinoCommandCatalog(exact).filter(c=>c.name==="OffsetFace")).toHaveLength(1);
    expect(findCommandSpec("of",{of:"OffsetFace"},exact)?.name).toBe("OffsetFace");
    expect(suggestCommands("Offset",30,undefined,exact).some(c=>c.name==="OffsetFace")).toBe(true);
  });
  it("preserves verbatim numeric units and supplies no fallback face offset",()=>{
    const spec=findCommandSpec("_OffsetFace",undefined,exact)!;
    expect(spec.category).toBe("Solid");
    expect(spec.prompt).toContain("Distance=");
    expect(spec.options?.map(o=>o.key)).toEqual(["Distance"]);
    expect(resolveCommandInput("OffsetFace",undefined,exact)).toMatchObject({
      spec,rawArgs:"",options:{},hasExplicitArgs:false,
    });
    expect(resolveCommandInput("OffsetFace distance=-250 mm",undefined,exact)).toMatchObject({
      spec,rawArgs:"distance=-250 mm",hasExplicitArgs:true,
    });
    expect(resolveCommandInput("OffsetFace distance=-250mm",undefined,exact)?.explicitOptions?.has("Distance")).toBe(true);
    expect(resolveCommandInput("OffsetFace -250mm",undefined,exact)?.options.Distance).toBeUndefined();
  });
  it("offers exact selected-edge semantics without changing ordinary MoveEdge defaults or other commands",()=>{
    const ordinary=findCommandSpec("MoveEdge")!;
    const precise=findCommandSpec("MoveEdge",undefined,exact)!;
    expect(ordinary.summary).toContain("longest mesh edge");
    expect(precise.summary).toContain("selected exact edge");
    expect(precise.prompt).toContain("Delta=");
    expect(precise.prompt).not.toMatch(/enter|longest|mesh/i);
    expect(suggestCommands("MoveEdge")[0]).toBe(ordinary);
    expect(suggestCommands("MoveEdge",10,undefined,exact)[0]).toBe(precise);
    expect(resolveCommandInput("MoveEdge")?.options.Delta).toBe("0,0,2");
    expect(resolveCommandInput("MoveEdge",undefined,exact)?.options).toEqual({});
    expect(resolveCommandInput("MoveEdge 0,0,2",undefined,exact)?.options.Delta).toBeUndefined();
    const delta=resolveCommandInput("MoveEdge Delta=1m,-250mm,0",undefined,exact)!;
    expect(delta.rawArgs).toBe("Delta=1m,-250mm,0");
    expect(delta.options.Delta).toBe("1m,-250mm,0");
    expect(rhinoCommandCatalog(exact).filter(c=>c.name==="MoveEdge")).toEqual([precise]);
    expect(findCommandSpec("Box",undefined,exact)).toBe(findCommandSpec("Box"));
  });
});
