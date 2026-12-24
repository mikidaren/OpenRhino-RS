import type {Camera,WebGLRenderer} from "three";

type GL=WebGL2RenderingContext;
type Sample={gl:GL;q:WebGLQuery;camera:Camera;renderer:WebGLRenderer;current:()=>boolean;attempts:number;timer?:ReturnType<typeof setTimeout>};

/** WebGL draw submission alone proves nothing about depth occlusion.
 * At most one nonblocking query per pane/camera (four total); never wait
 * synchronously for the GPU, and never read a result until available. */
export function watchUnionVisibleSamplesV2(owned:()=>boolean,accept:(proof:()=>boolean)=>void,retire:()=>void,requestFrame:()=>void){
  let live=true,open:Sample|undefined,proof:(()=>boolean)|undefined;
  const seen=new Set<Camera>(),pending=new Set<Sample>();
  function drop(s:Sample){
    if(!pending.delete(s))return;
    if(s.timer!==undefined)clearTimeout(s.timer);
    if(!s.gl.isContextLost())s.gl.deleteQuery(s.q);
  }
  function dispose(){
    live=false;
    if(open&&!open.gl.isContextLost()&&open.gl.getQuery(open.gl.ANY_SAMPLES_PASSED,open.gl.CURRENT_QUERY)===open.q){open.gl.endQuery(open.gl.ANY_SAMPLES_PASSED);}
    open=undefined;for(const s of pending)drop(s);
    for(const canvas of canvases){canvas.removeEventListener("webglcontextlost",invalidate);}
    canvases.clear();
    if(watch!==undefined){clearInterval(watch);watch=undefined;}
  }
  const invalidate=()=>{if(live){dispose();retire();}};
  const canvases=new Set<HTMLCanvasElement>();let watch:ReturnType<typeof setInterval>|undefined;
  function poll(s:Sample){
    if(!live||!pending.has(s))return;
    if(!s.current()){invalidate();return;}
    if(s.gl.getQueryParameter(s.q,s.gl.QUERY_RESULT_AVAILABLE)){
      const visible=!!s.gl.getQueryParameter(s.q,s.gl.QUERY_RESULT);drop(s);
      if(visible&&!proof){
        proof=s.current;
        // A capture cannot authorize an offscreen/hidden result after the
        // camera, canvas, attachment or context has changed.
        watch=setInterval(()=>{if(proof&&!proof())invalidate();},65);
        accept(s.current);
      }
    }else if(++s.attempts>=32){drop(s);}
    else {
      // ANGLE may defer resolving depth queries across presentation boundaries.
      // Wake the normal renderer at most five times for a pending camera;
      // a redraw alone can never acknowledge a result.
      if((s.attempts&(s.attempts-1))===0)requestFrame();
      s.timer=setTimeout(()=>poll(s),Math.min(310,17*(1+s.attempts)));
    }
  }
  function before(renderer:WebGLRenderer,camera:Camera){
    if(!live||proof||open||seen.size>=4||seen.has(camera)||!owned()||renderer.getRenderTarget())return;
    const gl=renderer.getContext() as GL,canvas=renderer.domElement;
    if(!canvas?.isConnected||!canvas.width||!canvas.height||gl.isContextLost()||!gl.createQuery||
       gl.getQuery(gl.ANY_SAMPLES_PASSED,gl.CURRENT_QUERY))return;
    const q=gl.createQuery();if(!q)return;
    const position=camera.position.clone(),rotation=camera.quaternion.clone(),matrix=camera.matrixWorld.clone(),projection=camera.projectionMatrix.clone();
    const rect=canvas.getBoundingClientRect(),width=canvas.width,height=canvas.height;
    if(rect.width<=0||rect.height<=0){gl.deleteQuery(q);return;}
    const current=()=>{
      if(!live||!owned()||gl.isContextLost()||!canvas.isConnected||canvas.width!==width||canvas.height!==height||
        canvas.ownerDocument.visibilityState==="hidden"||!position.equals(camera.position)||!rotation.equals(camera.quaternion)||
        !matrix.equals(camera.matrixWorld)||!projection.equals(camera.projectionMatrix))return false;
      const now=canvas.getBoundingClientRect();return rect.x===now.x&&rect.y===now.y&&rect.width===now.width&&rect.height===now.height;
    };
    if(!current()){gl.deleteQuery(q);return;}
    const s={gl,q,camera,renderer,current,attempts:0};seen.add(camera);pending.add(s);open=s;
    if(!canvases.has(canvas)){canvases.add(canvas);canvas.addEventListener("webglcontextlost",invalidate);}
    gl.beginQuery(gl.ANY_SAMPLES_PASSED,q);
    if(gl.getQuery(gl.ANY_SAMPLES_PASSED,gl.CURRENT_QUERY)!==q){open=undefined;drop(s);}
  }
  function after(renderer:WebGLRenderer,camera:Camera){
    if(!open)return;
    const s=open;open=undefined;
    if(s.gl.isContextLost()||s.gl.getQuery(s.gl.ANY_SAMPLES_PASSED,s.gl.CURRENT_QUERY)!==s.q){invalidate();return;}
    s.gl.endQuery(s.gl.ANY_SAMPLES_PASSED);
    // This viewport renders on demand. Submit the query even when no next
    // RAF draws; flush is nonblocking (never finish/readPixels).
    s.gl.flush();
    if(!s.current()||s.camera!==camera||s.renderer!==renderer){invalidate();return;}
    queueMicrotask(()=>poll(s));
  }
  return {before,after,dispose};
}
