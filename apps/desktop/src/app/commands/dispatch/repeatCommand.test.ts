import { expect,it } from "vitest";
import { resolveCommandInput } from "../../../rhino/commands";
import { repeatCommand,type RepeatCommandPorts } from "./repeatCommand";

it("gives an active picker priority and never lets a repeated command mutate its history entry", async () => {
  const last = resolveCommandInput("Undo");
  if (!last) throw new Error("missing Undo command");
  let picker = true;
  const effects: string[] = [];
  let release = () => {};
  const awaiting = new Promise<void>(done => { release = done; });
  const ports: RepeatCommandPorts = {
    finishFeature: () => picker, creasePending: () => false, finishSubd: () => false,
    pendingCommand: () => null, interactive: () => null, finishInteractive: () => {}, promptOpen: () => false,
    last: () => last, markRepeating: value => effects.push("repeating:"+value),
    issue: async command => { command.options.testMutation = "changed"; effects.push(command.spec.name); await awaiting; },
    log: (kind,value) => effects.push(kind+":"+value),
  };
  repeatCommand(ports); expect(effects).toEqual([]);
  picker = false; repeatCommand(ports);
  expect(effects).toEqual(["command:Undo","repeating:true","Undo"]);
  expect(last.options).not.toHaveProperty("testMutation");
  release(); await awaiting; await Promise.resolve();
  expect(effects[effects.length-1]).toBe("repeating:false");
});
