import type {ExactPointDefinitionV2,ExactPointDraftV2} from "./exactPointCommandV2";
import {typedExactInputPointV2} from "./pathExactPointCommandsV2";
import type {Pt} from "./types";

/** Capture independent world-space points; Enter publishes exactly one transaction. */
export const standalonePointV2:ExactPointDefinitionV2={
  start(raw,context){
    const text=raw.trim().replace(/^center\s*=\s*/i,"");
    const initial=text?typedExactInputPointV2(text,context):undefined;
    if(raw.trim()&&(!initial||!initial.every(Number.isFinite)))return;
    const draft=(points:Pt[]):ExactPointDraftV2=>({
      points,canFinish:!!points.length,
      prompt:"Place point"+(points.length?" · Enter to finish · Undo last point":""),
      preview:cursor=>({meshes:[],curves:[],markers:[...points,cursor],guideLines:[]}),
      step(input){
        if(input.kind==="text"&&/^_?(u|undo)$/i.test(input.text))return draft(points.slice(0,-1));
        const point=input.kind==="point"?input.point:input.kind==="text"?
          typedExactInputPointV2(input.text.trim(),context,points[points.length-1]):undefined;
        if(point&&points.length<256&&point.length===3&&point.every(Number.isFinite))
          return draft([...points,[...point]]);
        if(input.kind!=="finish"||!points.length)return {error:"Pick up to 256 finite points, then press Enter."};
        const rows=points.map(([x,y,z],i)=>({id:i===0?context.id:crypto.randomUUID(),point:{x,y,z}}));
        return {command:rows.length===1?{type:"point",...rows[0]}:{type:"point_batch",points:rows}};
      },
    });
    return draft(initial?[initial]:[]);
  },
};
