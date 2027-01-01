import {expect,it,vi} from "vitest";
import {createOrientedBoxDraftV2} from "./orientedBoxDraftV2";
import type {M2Ghost} from "./m2ToolPortsV2";
const ghost=(revision:number):M2Ghost=>({lease:{documentId:"doc",revision},bodies:[],curves:[],points:[]});
const flush=async()=>{for(let i=0;i<10;i++)await Promise.resolve();};
it("serializes native peek retire and paints only the newest still-current answer",async()=>{
  const paint=vi.fn(),releases:((g:M2Ghost)=>void)[]=[];
  const peek=vi.fn(()=>new Promise<M2Ghost>(resolve=>releases.push(resolve)));
  const queue=createOrientedBoxDraftV2({current:()=>true,peek,paint});
  queue.hover({type:"box",height:2});await flush();
  queue.hover({type:"box",height:3});queue.hover({type:"box",height:4});await flush();
  expect(peek).toHaveBeenCalledTimes(1);
  releases[0]!(ghost(2));await flush();expect(peek).toHaveBeenCalledTimes(2);
  expect(peek).toHaveBeenLastCalledWith({type:"box",height:4});
  expect(paint).not.toHaveBeenCalledWith(ghost(2));
  releases[1]!(ghost(4));await flush();expect(paint).toHaveBeenLastCalledWith(ghost(4));
});
it("waits for native retirement before allowing submit and never paints a cancelled ghost",async()=>{
  const paint=vi.fn();let release!:(g:M2Ghost)=>void;
  const queue=createOrientedBoxDraftV2({current:()=>true,peek:()=>new Promise(resolve=>{release=resolve;}),paint});
  queue.hover({type:"box",height:4});await flush();
  let retired=false;const pending=queue.retire().then(()=>{retired=true;});
  await flush();expect(retired).toBe(false);
  release(ghost(4));await pending;expect(retired).toBe(true);expect(paint).not.toHaveBeenCalledWith(ghost(4));
});
it("discards a reply after owner/CPlane authority expires",async()=>{
  let current=true,release!:(g:M2Ghost)=>void;const paint=vi.fn();
  const queue=createOrientedBoxDraftV2({current:()=>current,peek:()=>new Promise(resolve=>{release=resolve;}),paint});
  queue.hover({type:"box",height:4});await flush();current=false;release(ghost(4));await flush();
  expect(paint).not.toHaveBeenCalledWith(ghost(4));
});

it("invalid hover retires an in-flight preview and cannot resurrect it, while later aim may paint",async()=>{
  const paint=vi.fn(),releases:((g:M2Ghost)=>void)[]=[];
  const peek=vi.fn(()=>new Promise<M2Ghost>(resolve=>releases.push(resolve)));
  const queue=createOrientedBoxDraftV2({current:()=>true,peek,paint});
  queue.hover({type:"box",height:2});await flush();
  queue.hover(undefined);expect(paint).toHaveBeenLastCalledWith(undefined);
  releases[0]!(ghost(2));await flush();expect(paint).not.toHaveBeenCalledWith(ghost(2));
  queue.hover({type:"box",height:4});await flush();releases[1]!(ghost(4));await flush();
  expect(paint).toHaveBeenLastCalledWith(ghost(4));
});

it("passive Box keeps a completed frame through valid motion and lets confirmation supersede a delayed read",async()=>{
  const paint=vi.fn(),signals:AbortSignal[]=[],resolutions:((g:M2Ghost)=>void)[]=[];
  const peek=vi.fn((_command,signal?:AbortSignal)=>new Promise<M2Ghost>(resolve=>{signals.push(signal!);resolutions.push(resolve);}));
  const queue=createOrientedBoxDraftV2({current:()=>true,readOnly:true,peek,paint});
  queue.hover({type:"box",height:1});await flush();resolutions[0]!(ghost(1));await flush();
  expect(paint).toHaveBeenLastCalledWith(ghost(1));
  for(let h=2;h<=30;h++){queue.hover({type:"box",height:h});await flush();}
  expect(peek).toHaveBeenCalledTimes(2);expect(paint).toHaveBeenCalledTimes(1);
  resolutions[1]!(ghost(2));await flush();expect(peek).toHaveBeenCalledTimes(3);
  expect(peek.mock.calls[2]![0]).toEqual({type:"box",height:30});
  expect(paint).toHaveBeenLastCalledWith(ghost(1));
  await queue.retire();expect(signals[2]!.aborted).toBe(true);
  resolutions[2]!(ghost(30));await flush();expect(paint).toHaveBeenLastCalledWith(undefined);
});
