import {PerspectiveCamera,type WebGLRenderer} from "three";
import {describe,expect,it,vi,afterEach} from "vitest";
import {watchUnionVisibleSamplesV2} from "./unionVisibleSamplesV2";
afterEach(()=>vi.useRealTimers());
function fixture(){
  let live=true,available=false,query:unknown=null,lost=false;
  const gl={flush:vi.fn(),ANY_SAMPLES_PASSED:1,CURRENT_QUERY:2,QUERY_RESULT_AVAILABLE:3,QUERY_RESULT:4,isContextLost:()=>lost,
    createQuery:vi.fn(()=>({})),deleteQuery:vi.fn(),getQuery:()=>query,
    beginQuery:vi.fn((_t:number,q:unknown)=>{query=q;}),endQuery:vi.fn(()=>{query=null;}),
    getQueryParameter:vi.fn((_q:unknown,p:number)=>{if(p===3)return available;if(!available)throw Error("blocking read");return true;})};
  const canvas={width:100,height:80,isConnected:true,ownerDocument:{visibilityState:"visible"},addEventListener:vi.fn(),removeEventListener:vi.fn(),getBoundingClientRect:()=>({x:0,y:0,width:100,height:80})};
  const renderer={getContext:()=>gl,domElement:canvas,getRenderTarget:()=>null} as unknown as WebGLRenderer;
  const ack=vi.fn(),retire=vi.fn(),wake=vi.fn(),w=watchUnionVisibleSamplesV2(()=>live,ack,retire,wake);
  const draw=(camera=new PerspectiveCamera())=>{w.before(renderer,camera);w.after(renderer,camera);};
  return {gl,w,ack,retire,wake,canvas,renderer,draw,ready(){available=true;},lose(){lost=true;},expire(){live=false;}};
}
describe("bounded nonblocking visibility receipts",()=>{
  it("polls rather than fetching a pending result; at most four pane queries",async()=>{
    vi.useFakeTimers();const f=fixture();
    for(let i=0;i<15;i++)f.draw();
    await vi.runAllTimersAsync();expect(f.gl.createQuery).toHaveBeenCalledTimes(4);
    expect(f.gl.getQueryParameter.mock.calls.every(c=>c[1]===3)).toBe(true);
    expect(f.wake).toHaveBeenCalledTimes(20);expect(f.gl.getQueryParameter).toHaveBeenCalledTimes(128);expect(f.gl.deleteQuery).toHaveBeenCalledTimes(4);expect(f.ack).not.toHaveBeenCalled();f.w.dispose();
  });
  it("a retired lease discards pending result and listeners; a late tick cannot ACK",async()=>{
    vi.useFakeTimers();const f=fixture();f.draw();await Promise.resolve();f.w.dispose();f.ready();
    await vi.advanceTimersByTimeAsync(300);expect(f.gl.deleteQuery).toHaveBeenCalledOnce();expect(f.ack).not.toHaveBeenCalled();expect(f.canvas.removeEventListener).toHaveBeenCalledOnce();
  });
  it("revokes camera or canvas size changes even after a positive result",async()=>{
    vi.useFakeTimers();const f=fixture();f.ready();f.draw();await Promise.resolve();
    expect(f.ack).toHaveBeenCalledOnce();f.canvas.width=200;expect(f.ack.mock.calls[0][0]()).toBe(false);
    await vi.advanceTimersByTimeAsync(100);expect(f.retire).toHaveBeenCalledOnce();f.w.dispose();
  });
  it("context loss before result refuses and never queries a lost context",async()=>{
    vi.useFakeTimers();const f=fixture();f.draw();f.lose();await Promise.resolve();
    expect(f.retire).toHaveBeenCalledOnce();expect(f.gl.getQueryParameter).not.toHaveBeenCalled();expect(f.ack).not.toHaveBeenCalled();
  });
});
