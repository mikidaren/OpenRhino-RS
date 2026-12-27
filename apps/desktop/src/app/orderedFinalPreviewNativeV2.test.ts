import {expect,it,vi} from "vitest";
import {createExactAuthoringV2} from "./exactAuthoringV2";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {createOrderedExactEditV2,type EditHit} from "./orderedExactEditV2";
import type {SplitPreviewPortV2} from "./splitResultPreviewV2";

const env=(globalThis as {process?:{env:Record<string,string|undefined>}}).process?.env;
const p=(x:number,y:number,z=0)=>({x,y,z});
const chart={origin:p(0,0),x_axis:p(1,0),y_axis:p(0,1),normal:p(0,0,1)};
const hit=(id:string):EditHit=>({id,kind:"curve",owns:()=>true});
type Split={type:"replace_exact";edit:{cutters:string[]}};
type Request={op:string;command?:Split|{type:"preview";edit:Split}|{type:"cancel_preview"}};

it.skipIf(!env?.TOMO_ORDERED_FINAL_WASM||!env?.TOMO_ORDERED_FINAL_GLUE)(
  "one fast Enter stages the actual final native cutter set and accepts its renderer receipt before writing",async()=>{
    const fsName:string="node:fs";
    const {readFileSync}=await import(/* @vite-ignore */fsName) as {
      readFileSync(path:string):Uint8Array;readFileSync(path:string,encoding:"base64"):string;
    };
    const moduleName="data:text/javascript;base64,"+readFileSync(env!.TOMO_ORDERED_FINAL_GLUE!,"base64");
    const kernel=await import(/* @vite-ignore */moduleName) as {
      initSync(input:{module:Uint8Array}):void;session_command_v2(raw:string):string;
    };
    kernel.initSync({module:readFileSync(env!.TOMO_ORDERED_FINAL_WASM!)});
    let current:KernelReadProjectionV2|undefined;
    let release!:()=>void,submitted!:()=>void,paused=false;
    const responseHeld=new Promise<void>(resolve=>{release=resolve;});
    const firstStage=new Promise<void>(resolve=>{submitted=resolve;});
    const requests:Request[]=[];
    const controller=createExactAuthoringV2({documentId:"fast-enter-native",chordTolerance:.001,
      project:projectKernelReadReplyV2,publish(view){current=view;return true;},
      client:{async send(raw){
        const q:Request=JSON.parse(raw);requests.push(q);
        const output=kernel.session_command_v2(raw);
        if(q.command?.type==="preview"&&!paused){
          paused=true;submitted();await responseHeld;
        }
        return {kind:"reply",output};
      }}});
    await controller.open();
    for(const [id,start,end] of [
      ["rail",p(-5,0),p(5,0)],["left",p(-2,-2),p(-2,2)],["right",p(2,-2),p(2,2)],
    ] as const)expect((await controller.execute(current!,{type:"line",id,start,end})).kind).toBe("published");
    const paint=vi.fn<SplitPreviewPortV2["paint"]>(),execute=vi.fn(controller.execute);
    const tool=createOrderedExactEditV2({
      current:()=>current,selected:()=>[hit("rail")],clear:()=>{},session:()=>null,setSession:()=>{},
      mint:()=>"parts",report:()=>{},execute,peek:async()=>undefined,paint:()=>{},
      splitPreview:{observeFrame:true,paint,async peek(lease,cmd,kinds){
        const r=await controller.peekM2(lease,cmd,kinds);
        if(r.kind==="projection")return {lease,bodies:r.projection.caches,curves:r.projection.curveCaches??[],points:r.projection.pointCaches??[]};
      }},
    });
    tool.start("Split","","m",chart);
    tool.pick(hit("left"));
    await firstStage;
    tool.pick(hit("right"));
    const onlyEnter=tool.finish();
    expect(execute).not.toHaveBeenCalled();
    release();await tool.settled();
    expect(execute).not.toHaveBeenCalled();
    const preview=paint.mock.lastCall?.[0];
    expect(preview?.curves).toHaveLength(3);
    preview?.rendered?.();await onlyEnter;
    const attempts=requests.flatMap(q=>q.command?.type==="preview"?[q.command.edit]:[]);
    expect(attempts.map(c=>c.edit.cutters)).toEqual([["left"],["left","right"]]);
    const writes=requests.flatMap(q=>q.command?.type==="replace_exact"?[q.command]:[]);
    expect(writes).toEqual([attempts[1]]);
    expect(current!.revision).toBe(4);
    expect(current!.curveCaches?.map(c=>c.entityId).sort()).toEqual(["left","parts:0:0","parts:0:1","parts:0:2","right"]);
  });
