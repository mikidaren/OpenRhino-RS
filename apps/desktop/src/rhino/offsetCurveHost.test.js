import A from 'node:assert/strict';import { it } from 'vitest'; import rawApp from '../App.tsx?raw';import ts from 'typescript';
import {createElement as h} from 'react'; import {renderToStaticMarkup} from 'react-dom/server';
import {RhinoLayerPanel} from '../components/RhinoLayerPanel';
import {DocumentStore} from '../app/documentStore';
import {executeGapFillR610Command} from './gapFillR610';
import {resolveCommandInput} from './commands';
import {setLayerMask,trimLayerOwners} from '../app/layerMasks';
import {clone,rgbCss,uid} from '../app/sceneHelpers';
import {serializeTomo3DProjectStrict,deserializeTomo3DProject} from '../core/projectIO';
const S=rawApp;
const ast=ts.createSourceFile("App.tsx",S,99,true,4);
const callbacks=["allMeshesNow","resolveSelected","resolveSelectedCurves","resolveSelectedCurve","publishPatch","commit","applyLayerStateEntries","uniqueCurveName","capturePackValidity"];
const renders=["layerInfos","layersForInspector","toggleLayerMask","toggleLayerVisible","toggleLayerLock","selectActiveLayer","selectLayerObjects"];
const defs={};let leaseSource;
(function visit(n){
 if (ts.isVariableDeclaration(n) && n.name.getText(ast)==="offsetCurveLease") leaseSource=n.initializer.getText(ast);
 if(ts.isVariableDeclaration(n)&&[...callbacks,...renders].includes(n.name.getText(ast))){
  const name=n.name.getText(ast),i=n.initializer;
  defs[name]=((callbacks.includes(name)&&name!=="capturePackValidity")||(name==="layerInfos"||name==="layersForInspector")?i.arguments[0]:i).getText(ast);
 }
 ts.forEachChild(n,visit);
})(ast);
A.equal(Object.keys(defs).length,callbacks.length+renders.length);A(leaseSource);
const cap="const offsetCurveLease="+leaseSource+";";
const lines=(names)=>names.map(n=>"const "+n+"="+defs[n]+";").join("\n");
const start=S.indexOf("await executeGapFillR610CommandLazy("), from=S.indexOf("          addCurves: (curves, label) => {",start), stop=S.indexOf("          updateMesh:",from);
A(start>0&&from>start&&stop>from);
const dispatch=S.slice(start,from).split("          annotations:")[0].replace("await executeGapFillR610CommandLazy","executeGapFillR610Command");
const add=S.slice(from,stop);
const draw="function render(){const layers=layersRef.current,sceneCurves=sceneCurvesRef.current,allMeshesRender=allMeshesNow(),hiddenMeshIds=hiddenMeshIdsRef.current,hiddenCurveIds=hiddenCurveIdsRef.current,lockedMeshIds=lockedMeshIdsRef.current,lockedCurveIds=lockedCurveIdsRef.current;"+
 "const layerInfos=("+defs.layerInfos+")(),layersForInspector=("+defs.layersForInspector+")();"+lines(renders.slice(2))+
 "return {layerInfos,layersForInspector,toggleLayerVisible,toggleLayerLock,selectActiveLayer,selectLayerObjects};}";
const appSource=ts.transpile(lines(callbacks)+"\n"+draw+
 "\nreturn {render,commit,cmd:(name, options, parsed, intervening)=>{lastNonEnterCommandRef.current=parsed;"+cap+"\nintervening?.();return "+dispatch+add+"log});}};",{target:9});
const ref=current=>({current}),pub=()=>{}, color=[60,120,180];
const curve=(id,layer,y,kind="Polyline")=>({id,layer,name:id,kind,closed:false,color,
 points:[{x:0,y,z:0},{x:6,y,z:0}]});
function fixture({count=true,kind="Polyline"}={}){
 const doc=new DocumentStore(),s=doc.getSnapshot,logs=[];
 const p=curve("source","Input",0,kind), w=curve("target-witness","Output",6), cs=ref([]), ms=ref([]);
 const lm=ref([]),lc=ref([]), lyr=ref([{name:"Input",color},{name:"Output",color}]), active=ref("Input");
 const extra=()=>({ms:ms.current,cs:cs.current,lm:lm.current,lc:lc.current,lyr:lyr.current,active:active.current});
 const restore=x=>{ms.current=x.ms;cs.current=x.cs;lm.current=x.lm;lc.current=x.lc;lyr.current=x.lyr;active.current=x.active;};
 doc.commit({sceneMeshes:[],sceneCurves:count?[p,w]:[p]},extra,pub);doc.clear();
 const dynamic={graphRef:ref(null),referenceEpochRef:ref(0),offsetCurveLayerEpoch:ref(0),coldIntent:ref({}),lastNonEnterCommandRef:ref(null),
   pendingEditCurrent:()=>true,ownsAiSession:undefined,viewportInteractionGeneration:()=>0,
   selectedAnnotationIdRef:ref(null),selectedLightIdRef:ref(null),selectedClippingSectionIdRef:ref(null),nativeSubDSelectionRef:ref([]),exactRegistry:ref(null),documentStore:doc,...doc.refs, selectedMeshIdsRef:ms,selectedCurveIdsRef:cs,lockedMeshIdsRef:lm,lockedCurveIdsRef:lc,layersRef:lyr,activeLayerRef:active,
   subObjectRef:ref(null),physicalEdgeRef:ref([]),resultRef:ref(null),interactiveSessionRef:ref(null),hoverPointRef:ref([0,0,0]),
   rhinoOptionsRef:ref({units:"m"}),nameSeqRef:ref({}),lastCurveRef:ref(null),lang:"en-US",clone,uid,rgbCss,trimLayerOwners,setLayerMask,
   endColdStart:()=>{},blockMemberIndex:()=>new Map(),takeSnapshot:extra,setActiveLayer:()=>{},setLayers:()=>{},
   setLockedCurveIds:()=>{},setLockedMeshIds:()=>{},setSelectedMeshIds:()=>{},setSelectedCurveIds:()=>{},
   executeGapFillR610Command,log:(...a)=>logs.push(a)};
 const o=new Function(...Object.keys(dynamic),appSource)(...Object.values(dynamic));
 const panel=()=>{
  const box=o.render();
  const prop={layers:box.layersForInspector,activeLayer:active.current,objectCounts:Object.fromEntries(box.layerInfos.map(l=>[l.name,l.curveIds.length+l.meshIds.length])),
    language:"en",onSelectActiveLayer:box.selectActiveLayer,onToggleLocked:box.toggleLayerLock,onToggleVisible:box.toggleLayerVisible,
    onSelectLayerObjects:box.selectLayerObjects,onChangeColor:()=>{},onAddLayer:()=>{},onDeleteLayer:()=>{}};
  const markup=renderToStaticMarkup(h(RhinoLayerPanel,prop));
  return {prop,markup, enabled:label=>{const btn=markup.match(/<button[^>]+>/g).find(b=>b.includes('aria-label="'+label+'"'));A(btn,label);return !/\sdisabled(?:=|\s|>)/.test(btn);}};
 };
 const save=()=>{const sc=s();const r=deserializeTomo3DProject(serializeTomo3DProjectStrict({meshes:sc.sceneMeshes,curves:sc.sceneCurves,
  layers:lyr.current,activeLayer:active.current,lockedMeshIds:lm.current,lockedCurveIds:lc.current,hiddenMeshIds:sc.hiddenMeshIds,hiddenCurveIds:sc.hiddenCurveIds}));A(r.ok);return r.project;};
 return {doc,p,w,logs,prop:panel,save,extra,undo:()=>doc.undo(extra,restore),redo:()=>doc.redo(extra,restore),
  cmd:(raw,intervening)=>{const v=resolveCommandInput(raw);A(v&&v.spec.name==="Offset");A(o.cmd(v.spec.name,v.options,v,intervening));}};
}

it("production LayerPanel callbacks never offset into or from a masked layer",()=>{
for(const toggle of ["onToggleLocked","onToggleVisible"]){
 for(const name of ["Input","Output"]){
  const f=fixture();f.prop().prop.onSelectActiveLayer("Output");f.prop().prop.onSelectLayerObjects("Input");
  f.prop().prop[toggle](name);
  const masked=f.save(),beforeMarker=[f.doc.revision,f.doc.marker];
  if(name==="Output")A.deepEqual(f.extra().cs,["source"]);else A.deepEqual(f.extra().cs,[]);
  f.cmd("Offset Distance=250mm");A.equal(f.logs.at(-1)[0],"error");A.match(f.logs.at(-1)[1],/writable current layer/);
  A.deepEqual(f.save().curves,masked.curves);A.deepEqual([f.doc.revision,f.doc.marker],beforeMarker);
  A(f.undo()); // The layer toggle, not a pointless Offset checkpoint.
  A(f.redo());
 }
}
});
it("ordinary Line and Polyline keep source and offset on current writable layer with one Undo and reopen",()=>{
for(const k of ["Line","Polyline"]){
 const f=fixture({kind:k});f.prop().prop.onSelectActiveLayer("Output");f.prop().prop.onSelectLayerObjects("Input");
 const original=f.save(),oldrev=f.doc.revision;
 f.cmd("Offset Distance=250mm");A.equal(f.doc.revision,oldrev+1);
 const result=f.save(),copy=result.curves.at(-1);
 A.deepEqual(result.curves.slice(0,2),original.curves);
 A.equal(result.curves[0].id,"source");A.notEqual(copy.id,"source");A.equal(copy.layer,"Output");A.equal(copy.kind,k);
 A.deepEqual(copy.points,[{x:0,y:.25,z:0},{x:6,y:.25,z:0}]);
 A(f.undo());A.deepEqual(f.save().curves,original.curves);
 A(f.redo());A.deepEqual(f.save().curves,result.curves);
}
});
it("stale current layer including nontransactional ABA refuses before writes",()=>{
{
 const f=fixture();f.prop().prop.onSelectActiveLayer("Output");f.prop().prop.onSelectLayerObjects("Input");
 const before=f.save(), m=f.doc.marker;
 f.cmd("Offset Distance=250mm",()=>{
   f.prop().prop.onSelectActiveLayer("Input");
   f.prop().prop.onSelectActiveLayer("Output");
 });
 A.equal(f.extra().active,"Output");
 A.equal(f.doc.marker,m);A.deepEqual(f.save().curves,before.curves);A.equal(f.logs.at(-1)[0],"error");
}
{
 const f=fixture();f.prop().prop.onSelectActiveLayer("Output");f.prop().prop.onSelectLayerObjects("Input");
 const before=f.save(), m=f.doc.marker;
 f.cmd("Offset Distance=250mm",()=>f.prop().prop.onSelectActiveLayer("Input"));
 A.equal(f.extra().active,"Input");A.equal(f.doc.marker,m);A.deepEqual(f.save().curves,before.curves);A.equal(f.logs.at(-1)[0],"error");
}
});
it("stale source changed through the actual layer selection callback never writes",()=>{
{
 const f=fixture();f.prop().prop.onSelectActiveLayer("Output");f.prop().prop.onSelectLayerObjects("Input");
 const before=f.save();
 f.cmd("Offset Distance=250mm",()=>f.prop().prop.onSelectLayerObjects("Output"));
 A.deepEqual(f.extra().cs,["target-witness"]);A.deepEqual(f.save().curves,before.curves);A.equal(f.logs.at(-1)[0],"error");
 A(f.undo());A.deepEqual(f.extra().cs,["source"]); // actual selection action only
}
});
