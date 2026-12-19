import { expect, it, vi } from "vitest";
import {
  findCommandSpec, loadRhinoCommandCopy, resolveCommandInput,
  rhinoCommandCopyReady, subscribeRhinoCommandCopy, suggestCommands,
} from "./commands";

it("completes and parses the first key without requesting optional copy, then hydrates the same entries", async () => {
  const exact = {authority:"exactV2"} as const;
  const box = findCommandSpec("_B", {B:"Box"})!;
  const line = findCommandSpec("L", undefined, exact)!;
  const suggestions = suggestCommands("bo", 4, {B:"Box"});
  expect(suggestions[0]).toBe(box);
  expect(rhinoCommandCopyReady()).toBe(false);
  expect(box.summary).toBe("");
  expect(box.prompt).toContain("Box");
  expect(line.prompt).toContain("From=");
  expect(resolveCommandInput("_B 10,20,30", {B:"Box"})).toMatchObject({
    spec:box, options:{Width:"10",Depth:"20",Height:"30"}, hasExplicitArgs:true,
  });
  expect(resolveCommandInput("L", undefined, exact)?.options).toEqual({});
  expect(rhinoCommandCopyReady()).toBe(false);

  const loaded = vi.fn();
  const unsubscribe = subscribeRhinoCommandCopy(loaded);
  const preload = loadRhinoCommandCopy();
  expect(loadRhinoCommandCopy()).toBe(preload);
  await preload;
  unsubscribe();
  expect(loaded).toHaveBeenCalledTimes(1);
  expect(rhinoCommandCopyReady()).toBe(true);
  expect(box.summary).toMatch(/box/i);
  expect(box.prompt).toBe("Box options — enter dimensions or press Enter/Space to accept");
  expect(suggestCommands("bo")[0]).toBe(box);
  expect(findCommandSpec("L", undefined, exact)).toBe(line);
  expect(resolveCommandInput("_B 10,20,30", {B:"Box"})?.spec).toBe(box);
});
