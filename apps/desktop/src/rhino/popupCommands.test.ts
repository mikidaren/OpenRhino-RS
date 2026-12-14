import {expect,it} from "vitest";
import {popupCommands} from "./popupCommands";

it("keeps distinct names only; never repeats an argument, macro, delete or implicit Enter",()=>{
  const logs = ["Box 1 2 3","ze","Box 8 9 10","Delete","Enter","Move;Delete"].map(text=>({kind:"command" as const,text}));
  const groups = popupCommands(["Box","Line"],logs,undefined,"en","");
  expect(groups.map(g=>g.items.map(s=>s.name))).toEqual([["Box","ZoomExtents"],["Line"]]);
});
it("finds Chinese names and live aliases without presenting a shadowed command",()=>{
  expect(popupCommands([],[],{},"zh-CN","长方体")[0].items[0].name).toBe("Box");
  expect(popupCommands([],[],{wide:"ZoomExtents"},"en","wide")[0].items[0].name).toBe("ZoomExtents");
  expect(popupCommands(["Line"],[],{Line:"Delete"},"en","")).toEqual([]);
});
