import { expect, it } from "vitest";
import { resolveCommandInput } from "../../rhino/commands";
import { readPushPullInput, createPushPullTextIntent } from "./pushPullInput";

const parsed=(raw:string)=>resolveCommandInput(raw)!;
it("distinguishes the catalog default from a supplied distance, including macro and mode-only paths",()=>{
  const bare=parsed("PushPull");
  expect(bare.options.Distance).toBe("3.0");
  for(const command of [bare,{...bare,hasExplicitArgs:true},parsed("PP Mode=Extrude")])
    expect(readPushPullInput(command,"m",true)).toEqual({kind:"prompt",extrude:true});
  expect(readPushPullInput(parsed("PushPull Mode=Extend"),"m",true)).toEqual({kind:"prompt",extrude:false});
  expect(readPushPullInput(parsed("PushPull Distance=3.0"),"m",true))
    .toEqual({kind:"ready",distance:3,extrude:true});
});
it("preserves the positional input, canonical and existing distance aliases and move mode",()=>{
  for(const raw of ["qq -250mm","PP Dist=-250mm","PushPull D=-250mm","PushPull Value=-250mm","PushPull Distance=-250mm"]){
    expect(readPushPullInput(parsed(raw),"m",false)).toEqual({kind:"ready",distance:-.25,extrude:false});
  }
  expect(readPushPullInput(parsed("PP Dist = -2 Mode=move"),"cm",true))
    .toEqual({kind:"ready",distance:-.02,extrude:false});
  expect(readPushPullInput(parsed("PushPull Dist=1 D=9 Value=8 Distance=7"),"m",true))
    .toEqual({kind:"ready",distance:1,extrude:true});
  for(const raw of ["PP Distance=0","PushPull -0.0","PP Value=NaN","PP D=unknown","PP Dist="])
    expect(readPushPullInput(parsed(raw),"m",true)).toMatchObject({kind:"invalid"});
});
it("takes at most one signed text reply, leaves empty input pending and revokes a stale pick",()=>{
  let current=true;
  const receive=createPushPullTextIntent("m",true,()=>current);
  expect(receive("")).toMatchObject({kind:"prompt"});
  expect(receive("Mode=Extend")).toMatchObject({kind:"prompt",extrude:false});
  expect(receive("D=0")).toMatchObject({kind:"invalid"});
  expect(receive("-500 mm")).toEqual({kind:"ready",distance:-.5,extrude:false});
  expect(receive("-500mm")).toEqual({kind:"stale"});
  const expired=createPushPullTextIntent("m",true,()=>current);
  current=false;
  expect(expired("1")).toEqual({kind:"stale"});
});
