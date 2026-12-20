type PrepareGumball = (updateForCamera:()=>void)=>void;
const prepareNormally:PrepareGumball = update=>update();

/** Let the first exact selection paint before the gizmo's first real draw
 * pays any remaining driver setup cost. Never delay an already drawn gizmo
 * or an ordinary (non-kernel) selection. */
export function createGumballFirstPaintGate() {
  let hasDrawn=false;
  let separatedBody:string|undefined;
  return {
    draw(root:{visible:boolean}, exactBodyId:string|undefined, drawComposite:(prepareGumball:PrepareGumball)=>boolean):boolean {
      if(!root.visible){
        separatedBody=undefined;
        drawComposite(prepareNormally);
        return false;
      }
      if(hasDrawn||!exactBodyId||separatedBody===exactBodyId){
        if(drawComposite(prepareNormally))hasDrawn=true;
        return false;
      }
      try {
        if(!drawComposite(update=>{
          // RhinoGumball.update reinstates visibility on every camera pass.
          update();
          root.visible=false;
        }))return false;
        separatedBody=exactBodyId;
        return true;
      } finally {
        root.visible=true;
      }
    },
    reset() {hasDrawn=false;separatedBody=undefined;},
  };
}
