// Read the last real document display and actual camera. Only choose screen
// coordinates here; normal pointer events must still pass production hit/capability checks.
([doc, body, kind, target, variation=0]) => {
  const read = proof.calls.findLast(c => c.request.op === "read" && c.reply.documentId === doc && c.reply.ok);
  if (!read) return null;
  for (const [scene, {camera, canvas, vp}] of proof.frames) {
    if (!canvas.isConnected || !(camera.isPerspectiveCamera||camera.isOrthographicCamera)) continue;
    const r = canvas.getBoundingClientRect(), triangles=[], edges=[];
    for (const {entityId,display:d} of read.reply.result.views) {
      if (d.kind !== "body" || d.status !== "ready") continue;
      const f=d.placement;
      const screen = ([x,y,z]) => {
        const xyz=["x","y","z"].map(k=>f.origin[k]+x*f.x_axis[k]+y*f.y_axis[k]+z*f.normal[k]);
        const p=camera.position.clone().set(...xyz).project(camera);
        return [r.left+(vp.x+(1+p.x)*vp.w/2)*r.width/canvas.width,
          r.bottom-(vp.y+(1+p.y)*vp.h/2)*r.height/canvas.height,p.z];
      };
      const p=d.positions.map(screen), e=d.edges.map(screen);
      d.triangleFaceIds.forEach((id,i)=>triangles.push({entityId,id,p:d.indices.slice(3*i,3*i+3).map(j=>p[j])}));
      d.edgeSegmentIds.forEach((id,i)=>edges.push({entityId,id,p:e.slice(2*i,2*i+2)}));
    }
    const candidates=[];
    // NDC depth interpolates linearly on a screen triangle.
    const depth=(x,y,[a,b,c])=>{
      const det=(b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1]);
      if(Math.abs(det)<.01)return null;
      const u=((b[1]-c[1])*(x-c[0])+(c[0]-b[0])*(y-c[1]))/det;
      const v=((c[1]-a[1])*(x-c[0])+(a[0]-c[0])*(y-c[1]))/det;
      if(u<-.00001||v<-.00001||u+v>1.00001)return null;
      return u*a[2]+v*b[2]+(1-u-v)*c[2];
    };
    const consider=(x,y,z,weight)=>{
      if(x<r.left+6||x>r.right-6||y<r.top+6||y>r.bottom-6||z < -1||z > 1)return;
      let first=Infinity, owner;
      for(const tri of triangles){
        const w=depth(x,y,tri.p);
        if(w!==null && w<first){first=w;owner=tri;}
      }
      if(!owner || owner.entityId!==body || (kind==="face" && owner.id!==target) ||
         (kind==="edge" && Math.abs(first-z)>1e-5))return;
      if(!document.elementFromPoint(x,y)?.closest(".viewport3d canvas"))return;
      // Keep face rays away from all model wires; the user's 4-pixel
      // sub-object aperture must not legitimately resolve one as an edge.
      if(kind==="face"){
        let nearest=Infinity;
        for(const {p:[a,b]} of edges){
          const dx=b[0]-a[0],dy=b[1]-a[1], ll=dx*dx+dy*dy;
          const t=ll?Math.max(0,Math.min(1,((x-a[0])*dx+(y-a[1])*dy)/ll)):0;
          nearest=Math.min(nearest,Math.hypot(x-a[0]-t*dx,y-a[1]-t*dy));
        }
        if(nearest<5)return;
        weight=nearest;
      }
      candidates.push({x,y,weight});
    };
    if(kind==="corner"){
      // Two distinct authored edges meet here: that ambiguity must not mint a pick.
      const endpoints=id=>edges.filter(e=>e.entityId===body&&e.id===id).flatMap(e=>e.p);
      for(const a of endpoints(target[0]))for(const b of endpoints(target[1])){
        if(Math.hypot(a[0]-b[0],a[1]-b[1])>.01||Math.abs(a[2]-b[2])>1e-6)continue;
        for(const dx of [-1,0,1])for(const dy of [-1,0,1])
          consider(a[0]+dx,a[1]+dy,a[2],Math.abs(dx)+Math.abs(dy));
      }
    } else if(kind==="edge"){
      for(const {entityId,id,p:[a,b]} of edges){
        if(entityId!==body||id!==target)continue;
        const dx=b[0]-a[0],dy=b[1]-a[1], len=Math.hypot(dx,dy);
        if(len<1)continue;
        for(const t of [.5,.35,.65])for(const off of [.7,-.7,0]){
          const x=a[0]+t*dx-off*dy/len,y=a[1]+t*dy+off*dx/len;
          consider(x,y,a[2]+t*(b[2]-a[2]),len-Math.abs(t-.5)+Math.abs(off)*.001);
        }
      }
    } else {
      if(kind==="face"){
        // Fine spline tessellation can have thousands of sub-pixel triangles.
        // Test screen cells over its actual silhouette rather than preferring
        // the largest triangle, which is often right against a boundary.
        let minX=Infinity,minY=Infinity,maxX=-Infinity,maxY=-Infinity;
        for(const t of triangles)if(t.entityId===body && t.id===target)for(const [x,y] of t.p){
          minX=Math.min(minX,x);maxX=Math.max(maxX,x); minY=Math.min(minY,y);maxY=Math.max(maxY,y);
        }
        if(Number.isFinite(minX))for(let i=1;i<12;i++)for(let j=1;j<12;j++)
          consider(minX+(maxX-minX)*i/12,minY+(maxY-minY)*j/12,0,0);
      }
      const area=t=>{const [a,b,c]=t.p;return Math.abs((b[0]-a[0])*(c[1]-a[1])-(c[0]-a[0])*(b[1]-a[1]));};
      const largest=triangles.filter(t=>t.entityId===body&&(kind!=="face"||t.id===target))
        .sort((a,b)=>area(b)-area(a)).slice(0,160);
      for(const {entityId,id,p:[a,b,c]} of largest){
        if(entityId!==body || (kind==="face" && id!==target))continue;
        const size=Math.abs((b[0]-a[0])*(c[1]-a[1])-(c[0]-a[0])*(b[1]-a[1]));
        if(size<1)continue;
        for (const [u,v] of [[1/3,1/3],[.20,.45],[.55,.22]]){
          const q=[0,1,2].map(k=>a[k]*u+b[k]*v+c[k]*(1-u-v));
          consider(q[0],q[1],q[2],size);
        }
      }
    }
    candidates.sort((a,b)=>b.weight-a.weight);
    if(candidates.length){const c=candidates[(variation*3)%candidates.length];return [c.x,c.y];}
  }
  return null;
}
