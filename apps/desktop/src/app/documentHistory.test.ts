import { describe, expect, it, vi } from "vitest";
import { DocumentHistory } from "./documentHistory";
import { createOpenGate } from "./projectOpen";

function editor() {
  const history = new DocumentHistory<number>();
  let value = 0;
  const capture = () => value;
  const apply = (n:number) => { value = n; };
  const edit = (n:number, mode: "record" | "update" | "replace" = "record") =>
    history.commit(capture, () => apply(n), mode);
  const undo = () => history.undo(capture, apply);
  const redo = () => history.redo(capture, apply);
  return { history, capture, apply, edit, undo, redo };
}

describe("synchronous document history", () => {
  it("two commits, two undos and two redos in one task use distinct snapshots", () => {
    const {history, capture, edit, undo, redo} = editor();
    edit(1); edit(2);
    expect([undo(), capture(), undo(), capture(), undo()]).toEqual([true,1,true,0,false]);
    expect([redo(), capture(), redo(), capture(), redo()]).toEqual([true,1,true,2,false]);
    expect(history.revision).toBe(6);
    undo(); edit(3);
    expect(redo()).toBe(false);
    expect(capture()).toBe(3);
    undo(); expect(capture()).toBe(1);
  });

  it("failed capture, publication and restore leave both stacks and versions alone", () => {
    const {history, capture, edit, undo, redo} = editor();
    edit(1); edit(2); undo();
    const {session, revision, marker} = history;
    const fail = () => { throw Error("invalid"); };
    const publish = vi.fn();
    expect(() => history.commit(fail, publish)).toThrow("invalid");
    expect(publish).not.toHaveBeenCalled();
    expect(() => history.commit(capture, fail)).toThrow("invalid");
    expect(() => history.commit(capture, fail, "replace")).toThrow("invalid");
    expect(() => history.undo(capture, fail)).toThrow("invalid");
    expect(() => history.redo(capture, fail)).toThrow("invalid");
    expect(history.session).toBe(session);
    expect(history.revision).toBe(revision);
    expect(history.marker).toBe(marker);
    expect([undo(),capture(),redo(),capture(),redo(),capture()]).toEqual([true,0,true,1,true,2]);
  });

  it("replacement retires both directions and pending tickets, even for equal geometry", () => {
    const {history, edit, undo, redo} = editor();
    const graph = {};
    const open = createOpenGate(() => ({session:history.session, revision:history.revision, graph}));
    edit(1); edit(2); undo();
    const prior = open(), session = history.session;
    edit(1,"replace");
    expect(history.session).not.toBe(session);
    expect(prior.unchanged()).toBe(false);
    expect(undo()).toBe(false);
    expect(redo()).toBe(false);
    const next = open();
    edit(2); undo();
    expect(next.unchanged()).toBe(false);
  });

  it("explicit checkpoint groups live updates and ClearUndo does not replace the document", () => {
    const {history, capture, edit, undo, redo} = editor();
    const {session, marker} = history;
    history.checkpoint(capture());
    expect(history.marker).not.toBe(marker);
    edit(1,"update"); edit(2,"update");
    expect([undo(),capture(),undo()]).toEqual([true,0,false]);
    expect([redo(),capture()]).toEqual([true,2]);
    edit(3); undo();
    history.clear();
    expect(history.session).toBe(session);
    expect(history.hasHistory).toBe(false);
    expect([undo(),redo(),capture()]).toEqual([false,false,2]);
  });

  it("retains the newest 40 changes without capturing on empty playback", () => {
    const {history, capture, apply, edit, undo, redo} = editor();
    for (let i=1; i<=45; i++) edit(i);
    for (let i=0; i<40; i++) expect(undo()).toBe(true);
    const read = vi.fn(capture);
    expect(history.undo(read,apply)).toBe(false);
    expect(read).not.toHaveBeenCalled();
    expect(capture()).toBe(5);
    for (let i=0; i<40; i++) expect(redo()).toBe(true);
    expect(capture()).toBe(45);
  });
});
