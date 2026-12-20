import {Group} from "three";
import {describe,expect,it} from "vitest";
import {createGumballFirstPaintGate} from "./gumballFirstPaint";

describe("first exact Gumball paint",()=>{
  it("draws the first highlighted composite before the first gizmo, then leaves later gizmos alone",()=>{
    const gate=createGumballFirstPaintGate(), root=new Group(), seen:boolean[]=[];
    const draw:Parameters<typeof gate.draw>[2]=prepare=>{
      prepare(()=>{root.visible=true;}); // Real RhinoGumball.update does this for every pane.
      seen.push(root.visible);
      return true;
    };
    expect(gate.draw(root,"box-a",draw)).toBe(true);
    expect(root.visible).toBe(true);
    expect(gate.draw(root,"box-a",draw)).toBe(false);
    expect(gate.draw(root,"box-b",draw)).toBe(false);
    expect(seen).toEqual([false,true,true]);
  });
  it("keeps the gizmo out of all four panes of the first highlighted composite",()=>{
    const gate=createGumballFirstPaintGate(), root=new Group(), seen:boolean[]=[];
    const composite:Parameters<typeof gate.draw>[2]=prepare=>{
      for(let i=0;i<4;i++){
        prepare(()=>{root.visible=true;});
        seen.push(root.visible);
      }
      return true;
    };
    expect(gate.draw(root,"box",composite)).toBe(true);
    expect(gate.draw(root,"box",composite)).toBe(false);
    expect(seen).toEqual([false,false,false,false,true,true,true,true]);
  });
  it("preserves ordinary gizmo immediacy and resets only when needed",()=>{
    const gate=createGumballFirstPaintGate(), root=new Group(), seen:boolean[]=[];
    const draw:Parameters<typeof gate.draw>[2]=prepare=>{
      prepare(()=>{root.visible=true;}); // Real RhinoGumball.update does this for every pane.
      seen.push(root.visible);
      return true;
    };
    expect(gate.draw(root,undefined,draw)).toBe(false);
    expect(gate.draw(root,"box",draw)).toBe(false);
    gate.reset();
    expect(gate.draw(root,"box",draw)).toBe(true);
    expect(seen).toEqual([true,true,false]);
  });
  it("restores visibility and does not consume separation after an unsuccessful or throwing composite",()=>{
    const gate=createGumballFirstPaintGate(), root=new Group();
    expect(gate.draw(root,"box",()=>false)).toBe(false);
    expect(()=>gate.draw(root,"box",prepare=>{
      prepare(()=>{root.visible=true;});
      expect(root.visible).toBe(false);
      throw new Error("lost context");
    })).toThrow("lost context");
    expect(root.visible).toBe(true);
    expect(gate.draw(root,"box",()=>true)).toBe(true);
    root.visible=false;
    expect(gate.draw(root,undefined,()=>true)).toBe(false);
    root.visible=true;
    expect(gate.draw(root,"box",()=>true)).toBe(true);
  });
});
