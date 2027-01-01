/** Annotation and scene-light metadata is the existing host document authority, not a second
 * geometry journal. Its positions in the timeline are the committed native
 * undo cursor. A native read never installs a host geometry snapshot. */
export type NativeAnnotationAnchor=Readonly<{owner:object;documentId:string;revision:number;undoDepth:number;redoDepth:number}>;
type Entry<E>={depth:number;value:E};
export class NativeAnnotationHistory<E>{
  #owner?:object;
  #documentId?:string;
  #past:Entry<E>[]=[];
  #future:Entry<E>[]=[];
  #redoLimit?:number;
  #expected?:{revision:number;direction:"undo"|"redo"};
  #matches(a:NativeAnnotationAnchor){return this.#owner===a.owner&&this.#documentId===a.documentId;}
  #bind(a:NativeAnnotationAnchor){
    if(this.#matches(a))return;
    this.#owner=a.owner;this.#documentId=a.documentId;this.#past=[];this.#future=[];this.#redoLimit=undefined;this.#expected=undefined;
  }
  record(a:NativeAnnotationAnchor,before:E){
    this.#bind(a);this.#past.push({depth:a.undoDepth,value:before});this.#future=[];
    // A new host edit creates a branch at the actual native cursor. The old
    // native redo tail must not leap across it from the product Undo/Redo UI.
    if(a.redoDepth>0)this.#redoLimit=Math.min(this.#redoLimit??Infinity,a.undoDepth);
  }
  canTravel(a:NativeAnnotationAnchor,direction:"undo"|"redo"){
    const stack=direction==="undo"?this.#past:this.#future;
    return this.#matches(a)&&stack[stack.length-1]?.depth===a.undoDepth;
  }
  travel(a:NativeAnnotationAnchor,direction:"undo"|"redo",capture:()=>E,restore:(value:E)=>void){
    if(!this.canTravel(a,direction))return false;
    const from=direction==="undo"?this.#past:this.#future,to=direction==="undo"?this.#future:this.#past;
    const current=capture(),entry=from[from.length-1];restore(entry.value);from.pop();to.push({depth:a.undoDepth,value:current});return true;
  }
  nativeRedoAllowed(a:NativeAnnotationAnchor){return !this.#matches(a)||this.#redoLimit===undefined||a.undoDepth<this.#redoLimit;}
  expect(a:NativeAnnotationAnchor,direction:"undo"|"redo"){
    this.#bind(a);const expected={revision:a.revision,direction};this.#expected=expected;
    return ()=>{if(this.#expected===expected)this.#expected=undefined;};
  }
  observe(before:NativeAnnotationAnchor,next:NativeAnnotationAnchor){
    if(!this.#matches(before))return;
    if(!this.#matches(next)){this.#bind(next);return;}
    const expected=this.#expected;this.#expected=undefined;
    const undo=next.undoDepth<before.undoDepth&&next.redoDepth>before.redoDepth;
    const redo=expected?.revision===before.revision&&expected.direction==="redo"&&next.undoDepth>before.undoDepth&&next.redoDepth<before.redoDepth;
    if(undo||redo)return;
    // A new native write supersedes the former redo branch. If a native
    // carrier cannot expose a different cursor for a newer edit, retire only
    // frames at that indistinguishable position rather than undo out of order.
    this.#future=[];this.#redoLimit=undefined;
    if(next.undoDepth<=before.undoDepth)this.#past=this.#past.filter(frame=>frame.depth<next.undoDepth);
  }
}
