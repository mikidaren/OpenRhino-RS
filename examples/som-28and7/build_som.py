"""SOM 28&7 Commercial Building (Chelsea, NYC) - Benchmark 4 extreme detailing test. R4a.
12 stories + setback penthouse, ~52.3 m total, 30.5 m (X, 7th Ave) x 24.4 m (Y, W 28th St).
R2 base: arch.sweep_profile mitered closed-path scalloped terracotta spandrel bands on all
4 facades; material.pbr black-glazed terracotta (34,36,42 / rough 0.22 / metal 0.14),
translucent low-E glass (128,176,204 / opacity 0.42 / rough 0.08 / metal 0.12) revealing
inset interior concrete floor slabs (212,210,204) + warm ceiling/core glow; bronze
mullions + SE entrance canopy via material.pbr (138,104,64 / rough 0.26 / metal 0.72).
Uses arch.fluted_pier, arch.window_bay, arch.sweep_profile, arch.extrude_profile,
arch.box_frame, arch.wall_openings, list.array_2d, list.collect_geometry,
transform.set_color, material.pbr.
Run (repo root): py examples/som-28and7/build_som.py
R4a: every eave/joint clipping bug fixed - piers start at WIN_Z and end 0.78 m
below the next spandrel band, ground piers stop at the ground lintel soffit,
SE corner mullion split per floor, continuous L-shaped entrance canopy with
stand-off brackets + tie-rods, penthouse piers flush under the roof soffit with
N/W piers added, bulkhead seated on the roof, pergola beams/slats seated, and
terrace glass/handrails/planters/party walls all seated on real supports.
Outputs: som.blueprint.json, som.obj/.mtl, som.step,
som_r3_hero.png (--views 4view, shaded), som_r3_persp.png (--views persp, shaded),
som_r3_technical.png (--views persp, technical)
"""
import json, math, pathlib, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "examples" / "som-28and7"
EXE = ROOT / "target" / "debug" / "openrhino.exe"

BX, BY = 30.5, 24.4
HX, HY = BX/2, BY/2
BAY = 3.05
GF_H, FL_H, N_FL = 6.2, 4.0, 10
TOP = GF_H + N_FL*FL_H            # 46.2
PH_BASE = TOP + 0.08              # 46.28 terrace paver top
PH_H = 4.6
PHX, PHY = 23.5, 17.4             # penthouse plan, 3.5 m setback
TERR=[34,36,42]; BRONZE=[138,104,64]; GLASS=[128,176,204]; CONC=[212,210,204]
MASO=[92,94,98]; GRAN=[156,158,162]; DARK=[58,62,68]; GREEN=[78,118,76]
INTSLAB=[212,210,204]; INTGLOW=[242,224,190]
COLORS={"Terracotta":TERR,"Bronze":BRONZE,"Glass":GLASS,"Concrete":CONC,
        "Masonry":MASO,"Granite":GRAN,"DarkMetal":DARK,"Planters":GREEN,
        "InteriorSlab":INTSLAB,"InteriorGlow":INTGLOW}
# bucket -> (r,g,b,opacity,roughness,metalness) applied via material.pbr in emit()
PBR_SPECS={
    "Terracotta":(34,36,42,1.0,0.22,0.14),      # black-glazed ceramic terracotta
    "Glass":(128,176,204,0.42,0.08,0.12),       # translucent low-E glazing
    "Bronze":(138,104,64,1.0,0.26,0.72),        # anodized bronze mullions/canopy
    "Concrete":(212,210,204,1.0,0.82,0.0),      # light structural concrete
    "InteriorSlab":(212,210,204,1.0,0.82,0.0),  # inset floor plates behind glass
    "InteriorGlow":(242,224,190,1.0,0.90,0.0),  # warm ceiling/core glow
}
BUCKETS={k:[] for k in COLORS}
nodes=[]; wires=[]; _c=[0]

def add(kind,params=None,label=None,nid=None):
    if nid is None:
        _c[0]+=1; nid=f"n{_c[0]}"
    nodes.append({"id":nid,"kind":kind,"position":[0,0],"params":params or {},"label":label})
    return nid
def wire(a,ap,b,bp):
    wires.append({"id":f"w{len(wires)+1}","from_node":a,"from_pin":ap,"to_node":b,"to_pin":bp})
def F(v): return {"kind":"Float","value":float(v)}
def I(v): return {"kind":"Int","value":int(v)}
def S(v): return {"kind":"String","value":v}
def B(v): return {"kind":"Bool","value":bool(v)}
def V3(p): return {"kind":"Vec3","value":{"x":float(p[0]),"y":float(p[1]),"z":float(p[2])}}
def VL(pts): return {"kind":"Vec3List","value":[{"x":float(p[0]),"y":float(p[1]),"z":float(p[2]) if len(p)>2 else 0.0} for p in pts]}
def emit(bucket,geo,rgb=None,name=""):
    rgb=rgb or COLORS[bucket]
    sc=add("transform.set_color",{"r":F(rgb[0]),"g":F(rgb[1]),"b":F(rgb[2]),"name":S(name)})
    wire(geo,"geometry",sc,"geometry")
    if bucket in PBR_SPECS:
        r,g,b,op,rough,metal=PBR_SPECS[bucket]
        pbr=add("material.pbr",{"r":F(r),"g":F(g),"b":F(b),"opacity":F(op),
                                "roughness":F(rough),"metalness":F(metal),
                                "name":S(name or bucket)})
        wire(sc,"geometry",pbr,"geometry"); BUCKETS[bucket].append(pbr); return pbr
    BUCKETS[bucket].append(sc); return sc
def box(bucket,w,d,h,c,rgb=None):
    n=add("solid.box",{"width":F(w),"depth":F(d),"height":F(h),"center":V3(c)})
    return emit(bucket,n,rgb)
def beam(bucket,p,q,w,d,rgb=None):
    n=add("solid.beam",{"start":V3(p),"end":V3(q),"width":F(w),"depth":F(d),"end_width":F(0.0),"end_depth":F(0.0)})
    return emit(bucket,n,rgb)
def rotz(geo,pin,cx,cy,deg):
    n=add("transform.rotate_z",{"angle_deg":F(deg),"center":V3((cx,cy,0))})
    wire(geo,pin,n,"geometry"); return n
def array2d(geo,cx,cy,sx,sy,sz):
    n=add("list.array_2d",{"count_x":I(cx),"count_y":I(cy),"step_x":F(sx),"step_y":F(sy),"step_z":F(sz),"merge":B(True)})
    wire(geo,"geometry",n,"geometry"); return n
def lin_array(geo,count,step):
    n=add("transform.linear_array",{"count":I(count),"step":V3(step)})
    wire(geo,"geometry",n,"geometry"); return n
def pier_node(origin,w,d,h,fd,seg=14):
    return add("arch.fluted_pier",{"width":F(w),"depth":F(d),"height":F(h),"flute_depth":F(fd),"segments":I(seg),"origin":V3(origin)})
def win_node(origin,w,h,recess=0.42,fw=0.09,cols=2,rows=2,mull=0.05):
    return add("arch.window_bay",{"width":F(w),"height":F(h),"recess_depth":F(recess),"frame_w":F(fw),"cols":I(cols),"rows":I(rows),"mullion_w":F(mull),"origin":V3(origin)})
def windows_rot(origin,w,h,deg,recess=0.42,fw=0.09,cols=2,rows=2,mull=0.05):
    n=win_node(origin,w,h,recess,fw,cols,rows,mull)
    if deg==0: return n,"frame",n,"glass"
    return rotz(n,"frame",origin[0],origin[1],deg),"geometry",rotz(n,"glass",origin[0],origin[1],deg),"geometry"
def windows_array(origin,w,h,deg,cx,cy,sx,sy,sz,cols=2,rows=2):
    f,fp,g,gp=windows_rot(origin,w,h,deg,cols=cols,rows=rows)
    def arr(src,pin):
        n=add("list.array_2d",{"count_x":I(cx),"count_y":I(cy),"step_x":F(sx),"step_y":F(sy),"step_z":F(sz),"merge":B(True)})
        wire(src,pin,n,"geometry"); return n
    emit("Bronze",arr(f,fp),BRONZE,"window_frame")
    emit("Glass",arr(g,gp),GLASS,"window_glass")
def windows_stack(origin,w,h,deg,count_y,step_y,cols=2,rows=2):
    """Row along Y (count_y x step_y) then stacked vertically over 10 floors."""
    f,fp,g,gp=windows_rot(origin,w,h,deg,cols=cols,rows=rows)
    def arr(src,pin):
        n=add("list.array_2d",{"count_x":I(1),"count_y":I(count_y),"step_x":F(0),"step_y":F(step_y),"step_z":F(0),"merge":B(True)})
        wire(src,pin,n,"geometry"); return n
    emit("Bronze",lin_array(arr(f,fp),N_FL,(0,0,FL_H)),BRONZE,"window_frame")
    emit("Glass",lin_array(arr(g,gp),N_FL,(0,0,FL_H)),GLASS,"window_glass")

# Orientation (probed): fluted_pier centred XY at origin, base origin.z, flute faces -Y.
# window_bay centred XY, base origin.z, opening -Y, glass recessed +Y.
# Rz(+90)->+X, Rz(180)->+Y, Rz(-90)->-X.

# 1) Plinth, interior slabs/core (visible through low-E glass), party walls
box("Granite",BX+3.5,BY+3.5,0.4,(0,0,0.2))
# R4a: party walls pulled outside the ±0.85 interior plate edge, seated on the
# slab top (z = 0.4) and running to TOP.
# Interior plates inset 0.85 m inside the facade line, behind the recessed glass
# plane (~0.57 m inside): floor plate top at window sill (ground 0.40, tower
# GF_H+0.78), warm ceiling plate at top of each glass bay.
box("InteriorSlab",BX-1.7,BY-1.7,0.32,(0,0,0.24),INTSLAB)                    # ground floor, top 0.40
box("InteriorGlow",BX-1.9,BY-1.9,0.28,(0,0,5.66),INTGLOW)                    # ground ceiling, top 5.80
slab=add("solid.box",{"width":F(BX-1.7),"depth":F(BY-1.7),"height":F(0.32),"center":V3((0,0,GF_H+0.62))})
emit("InteriorSlab",lin_array(slab,N_FL,(0,0,FL_H)),INTSLAB,"interior_floor_slab")
ceil=add("solid.box",{"width":F(BX-1.9),"depth":F(BY-1.9),"height":F(0.28),"center":V3((0,0,GF_H+3.86))})
emit("InteriorGlow",lin_array(ceil,N_FL,(0,0,FL_H)),INTGLOW,"interior_ceiling_glow")
box("InteriorGlow",9,7,TOP-GF_H,(-6,3,(TOP+GF_H)/2),INTGLOW)                # warm core
box("InteriorGlow",9,7,GF_H,(-6,3,GF_H/2),INTGLOW)
box("InteriorGlow",20,0.3,GF_H-0.4,(0,-4,(GF_H-0.4)/2+0.4),INTGLOW)          # retail back wall
# R4a fix 7: party walls seated on the slab top, shifted to y = HY-0.65 and
# x = -HX+0.65 (z = 0.4..TOP), clear of both the facade glass plane and the
# ±0.85 interior plate edge so nothing interpenetrates.
ops=";".join(f"{2.2+8.0*k},{GF_H+4.0*f+0.2},1.4,2.6" for f in range(N_FL+1) for k in range(3))
wall=add("arch.wall_openings",{"length":F(BX-1.3),"thickness":F(0.3),"height":F(TOP-0.4),"openings_csv":S(ops),"origin":V3((-HX+0.65,HY-0.65,0.4))})
emit("Masonry",wall,MASO,"party_wall_north")
wall_w=add("arch.wall_openings",{"length":F(BY-1.3),"thickness":F(0.3),"height":F(TOP-0.4),"openings_csv":S(ops),"origin":V3((-HX+0.65,-HY+0.65,0.4))})
emit("Masonry",rotz(wall_w,"geometry",-HX+0.65,-HY+0.65,90),MASO,"party_wall_west")

# 2) Tower facade floors 2-11
WIN_Z=GF_H+0.78; WIN_H=FL_H-0.78  # 3.22
# R4a fix 1: piers sit flush on the spandrel band top (WIN_Z) and stop flush
# under the next band, so the band reads as a continuous scalloped ribbon.
p=pier_node((-HX,-HY,WIN_Z),0.72,0.78,WIN_H,0.24)
emit("Terracotta",array2d(p,10,N_FL,BAY,0,FL_H),TERR,"pier_south")
windows_array((-HX+BAY/2,-HY+0.15,WIN_Z),2.36,WIN_H,0,10,N_FL,BAY,0,FL_H)
pe=pier_node((HX,-HY+BAY,WIN_Z),0.72,0.78,WIN_H,0.24)
emit("Terracotta",lin_array(array2d(rotz(pe,"geometry",HX,-HY+BAY,90),1,8,0,BAY,0),N_FL,(0,0,FL_H)),TERR,"pier_east")
windows_stack((HX-0.15,-HY+BAY/2,WIN_Z),2.36,WIN_H,90,8,BAY)
pn=pier_node((-HX+BAY,HY,WIN_Z),0.72,0.78,WIN_H,0.24)
emit("Terracotta",lin_array(array2d(rotz(pn,"geometry",-HX+BAY,HY,180),9,1,BAY,0,0),N_FL,(0,0,FL_H)),TERR,"pier_north")
windows_array((-HX+BAY/2,HY-0.15,WIN_Z),2.36,WIN_H,180,10,N_FL,BAY,0,FL_H)
pw=pier_node((-HX,-HY+BAY,WIN_Z),0.72,0.78,WIN_H,0.24)
emit("Terracotta",lin_array(array2d(rotz(pw,"geometry",-HX,-HY+BAY,-90),1,7,0,BAY,0),N_FL,(0,0,FL_H)),TERR,"pier_west")
windows_stack((-HX+0.15,-HY+BAY/2,WIN_Z),2.36,WIN_H,-90,8,BAY)
nw=pier_node((-HX,HY,WIN_Z),0.72,0.78,WIN_H,0.24)
emit("Terracotta",lin_array(nw,N_FL,(0,0,FL_H)),TERR,"pier_NW_corner")
# R4a fix 3: glazed SE corner mullion in clean floor-to-floor segments, recessed
# onto the glazing plane so it meets glass and spandrel bands without piercing.
box("Bronze",0.22,0.22,GF_H-0.4-0.4,(HX-0.15,-HY+0.15,(0.4+GF_H-0.4)/2),BRONZE)
cm=add("solid.box",{"width":F(0.22),"depth":F(0.22),"height":F(WIN_H),"center":V3((HX-0.15,-HY+0.15,WIN_Z+WIN_H/2))})
emit("Bronze",lin_array(cm,N_FL,(0,0,FL_H)),BRONZE,"corner_mullion_SE")

# 3) Mitered swept scalloped spandrel bands via arch.sweep_profile (R2, all 4 facades).
# Profile (u = outward along right=tangent x up, v = up from band base, band 0.78 high):
# stepped drip edge at base (0.44 out), concave flute relief (in 0.36 / out 0.44 / in 0.36)
# up the front face, stepped cap (0.42) under the window sill, back face 0.32 inside.
# Closed rectangular path on the facade line -> sweep miter scale 1/cos45 at each 90 deg
# corner gives razor-sharp mitered corners extending 0.44 m past each corner point.
SPANDREL_PROFILE=[[-0.32,0.0],[0.38,0.0],[0.44,0.08],[0.36,0.22],[0.44,0.38],
                  [0.36,0.52],[0.42,0.62],[0.42,0.78],[-0.32,0.78]]
SPANDREL_PATH=[[-HX,-HY,GF_H],[HX,-HY,GF_H],[HX,HY,GF_H],[-HX,HY,GF_H]]
sp=add("arch.sweep_profile",{"profile_xy_json":S(json.dumps(SPANDREL_PROFILE)),
                             "path_points_json":S(json.dumps(SPANDREL_PATH)),
                             "closed_path":B(True),"up":V3((0,0,1))})
emit("Terracotta",lin_array(sp,N_FL,(0,0,FL_H)),TERR,"spandrel_swept")

# 4) Double-height ground floor, 6.1 m double bays
# R4a fix 2: piers stop at the ground lintel soffit (window top 0.4+5.4 = 5.8)
# instead of running through the lintel header beams.
g=pier_node((-HX,-HY,0),0.9,0.85,GF_H-0.4,0.28)
emit("Terracotta",array2d(g,5,1,2*BAY,0,0),TERR,"ground_pier_south")
windows_array((-HX+BAY,-HY+0.15,0.4),5.3,5.4,0,5,1,2*BAY,0,0,cols=4,rows=2)
ge=pier_node((HX,-HY+2*BAY,0),0.9,0.85,GF_H-0.4,0.28)
emit("Terracotta",array2d(rotz(ge,"geometry",HX,-HY+2*BAY,90),1,3,0,2*BAY,0),TERR,"ground_pier_east")
windows_array((HX-0.15,-HY+BAY,0.4),5.3,5.4,90,1,4,0,2*BAY,0,cols=4,rows=2)
gn=pier_node((-HX+2*BAY,HY,0),0.9,0.85,GF_H-0.4,0.28)
emit("Terracotta",array2d(rotz(gn,"geometry",-HX+2*BAY,HY,180),4,1,2*BAY,0,0),TERR,"ground_pier_north")
windows_array((-HX+BAY,HY-0.15,0.4),5.3,5.4,180,5,1,2*BAY,0,0,cols=4,rows=2)
gw=pier_node((-HX,-HY+2*BAY,0),0.9,0.85,GF_H-0.4,0.28)
emit("Terracotta",array2d(rotz(gw,"geometry",-HX,-HY+2*BAY,-90),1,3,0,2*BAY,0),TERR,"ground_pier_west")
windows_array((-HX+0.15,-HY+BAY,0.4),5.3,5.4,-90,1,4,0,2*BAY,0,cols=4,rows=2)
# Ground lintel header beams: N/S run full width, E/W trimmed to BY-0.7 so the
# corners butt cleanly against the N/S beams with zero overlap.
box("Terracotta",BX,0.7,0.4,(0,-HY,GF_H-0.2),TERR); box("Terracotta",0.7,BY-0.7,0.4,(HX,0,GF_H-0.2),TERR)
box("Terracotta",BX,0.7,0.4,(0,HY,GF_H-0.2),TERR); box("Terracotta",0.7,BY-0.7,0.4,(-HX,0,GF_H-0.2),TERR)
# R4a fix 4: continuous L-shaped entrance canopy (top z = 5.00) whose inner
# edges stand off the pier outer faces (y = -HY-0.43, x = HX+0.43), so the slab
# never pierces the fluted ground piers. Extends round the SE corner.
CAN_Y=-HY-0.43; CAN_X=HX+0.43; CAN_T=5.00; CAN_B=4.65
can=add("arch.extrude_profile",{"points":VL([(HX-12.4,CAN_Y),(CAN_X,CAN_Y),
        (CAN_X,-HY+12.0),(HX+2.8,-HY+12.0),(HX+2.8,-HY-2.8),(HX-12.4,-HY-2.8)]),
        "height":F(CAN_T-CAN_B),"origin":V3((0,0,CAN_B))})
bulk=add("solid.box",{"width":F(6),"depth":F(4),"height":F(0.75),"center":V3((-8,5,51.325))})
col=add("list.collect_geometry",{"merge":B(True)})
wire(can,"geometry",col,"g0"); wire(bulk,"geometry",col,"g1")
emit("DarkMetal",col,DARK,"canopy_and_bulkhead")
# Bronze stand-off brackets land on the ground lintel soffit (5.8) and carry the
# canopy inner edge at 5.00; tie-rods anchor on the lintel face onto the canopy.
for x in (5.0,8.5,12.0,15.0):
    beam("DarkMetal",(x,-HY-0.36,5.8),(x,CAN_Y-0.12,CAN_T),0.12,0.12,DARK)
    beam("DarkMetal",(x,-HY-0.36,6.0),(x,-HY-2.2,CAN_T),0.07,0.07,DARK)
for y in (-10.5,-7.5,-4.5,-1.5):
    beam("DarkMetal",(HX+0.36,y,5.8),(CAN_X+0.12,y,CAN_T),0.12,0.12,DARK)
    beam("DarkMetal",(HX+0.36,y,6.0),(HX+2.2,y,CAN_T),0.07,0.07,DARK)

# 5) Penthouse + terrace + pergola (46.28..52.2)
box("Granite",BX,BY,0.08,(0,0,TOP+0.04),GRAN)
PHW_Z=PH_BASE+0.15; PH_WIN_H=4.17
PH_ROOF_B=PH_BASE+4.32           # 50.60 = penthouse roof soffit (and window head)
PH_PIER_H=PH_ROOF_B-PH_BASE      # 4.32, flush under the roof soffit
box("InteriorSlab",PHX-1.6,PHY-1.6,0.28,(0,0,PHW_Z-0.14),INTSLAB)  # penthouse floor plate behind clerestory glass
step_s=PHX/8
pp=pier_node((-PHX/2,-PHY/2,PH_BASE),0.6,0.65,PH_PIER_H,0.18,seg=12)
emit("Terracotta",array2d(pp,9,1,step_s,0,0),TERR,"penthouse_pier_south")
windows_array((-PHX/2+step_s/2,-PHY/2+0.12,PHW_Z),step_s-0.55,PH_WIN_H,0,8,1,step_s,0,0,cols=3,rows=2)
step_e=PHY/6
ppe=pier_node((PHX/2,-PHY/2+step_e,PH_BASE),0.6,0.65,PH_PIER_H,0.18,seg=12)
emit("Terracotta",array2d(rotz(ppe,"geometry",PHX/2,-PHY/2+step_e,90),1,5,0,step_e,0),TERR,"penthouse_pier_east")
windows_array((PHX/2-0.12,-PHY/2+step_e/2,PHW_Z),step_e-0.55,PH_WIN_H,90,1,6,0,step_e,0,cols=3,rows=2)
# R4a fix 5a: matching North + West penthouse piers (and both remaining corners)
# so the clerestory storey is enclosed on all four sides, flush under the roof.
ppn=pier_node((-PHX/2,PHY/2,PH_BASE),0.6,0.65,PH_PIER_H,0.18,seg=12)
emit("Terracotta",array2d(rotz(ppn,"geometry",-PHX/2,PHY/2,180),9,1,step_s,0,0),TERR,"penthouse_pier_north")
windows_array((-PHX/2+step_s/2,PHY/2-0.12,PHW_Z),step_s-0.55,PH_WIN_H,180,8,1,step_s,0,0,cols=3,rows=2)
ppw=pier_node((-PHX/2,-PHY/2+step_e,PH_BASE),0.6,0.65,PH_PIER_H,0.18,seg=12)
emit("Terracotta",array2d(rotz(ppw,"geometry",-PHX/2,-PHY/2+step_e,-90),1,5,0,step_e,0),TERR,"penthouse_pier_west")
windows_array((-PHX/2+0.12,-PHY/2+step_e/2,PHW_Z),step_e-0.55,PH_WIN_H,-90,1,6,0,step_e,0,cols=3,rows=2)
# Penthouse roof slab: soffit on the pier tops / window heads, top at 50.95
box("Concrete",PHX+0.4,PHY+0.4,0.35,(0,0,PH_ROOF_B+0.175),CONC)
bf=add("arch.box_frame",{"width":F(2.8),"depth":F(2.2),"height":F(3.0),"wall_t":F(0.2),"slab_t":F(0.2),"back_wall":B(True),"origin":V3((-13.5,4.0,PH_BASE))})
emit("Bronze",bf,BRONZE,"roof_pavilion_frame")
# R4a fix 7: glass seated on the pavers (PH_BASE) with the bronze handrail flush
# on the glass top (PH_BASE+1.08..1.16); E/W runs trimmed to BY-0.38 so the
# corners butt cleanly instead of interpenetrating the N/S runs.
GL_H=1.08; HR_Z=PH_BASE+1.12
box("Glass",BX-0.2,0.08,GL_H,(0,-HY+0.12,PH_BASE+GL_H/2),GLASS); box("Glass",BX-0.2,0.08,GL_H,(0,HY-0.12,PH_BASE+GL_H/2),GLASS)
box("Glass",0.08,BY-0.38,GL_H,(HX-0.12,0,PH_BASE+GL_H/2),GLASS); box("Glass",0.08,BY-0.38,GL_H,(-HX+0.12,0,PH_BASE+GL_H/2),GLASS)
box("Bronze",BX-0.2,0.14,0.08,(0,-HY+0.12,HR_Z),BRONZE); box("Bronze",BX-0.2,0.14,0.08,(0,HY-0.12,HR_Z),BRONZE)
box("Bronze",0.14,BY-0.38,0.08,(HX-0.12,0,HR_Z),BRONZE); box("Bronze",0.14,BY-0.38,0.08,(-HX+0.12,0,HR_Z),BRONZE)
# R4a fix 7: shrubs sit ONLY over real planter boxes, bedded on the soil top.
SOIL_Z=PH_BASE+0.55
for px in (-11,-4,3,10):
    box("Planters",5.5,0.9,0.55,(px,-HY+1.1,PH_BASE+0.28),GREEN)
    for k in (-1,0,1):
        s=add("solid.sphere",{"radius":F(0.42),"segments":I(10),"center":V3((px+1.7*k,-HY+1.1,SOIL_Z+0.42))})
        emit("Planters",s,GREEN,"shrub")
for py in (-7,0,7):
    box("Planters",0.9,5.5,0.55,(HX-1.1,py,PH_BASE+0.28),GREEN)
    for k in (-1,0,1):
        s=add("solid.sphere",{"radius":F(0.42),"segments":I(10),"center":V3((HX-1.1,py+1.7*k,SOIL_Z+0.42))})
        emit("Planters",s,GREEN,"shrub")
# Pergola columns rest on the terrace slab (PH_BASE) OUTSIDE the penthouse
# walls; canopy sits just above the penthouse roof slab (top 50.95 m):
# beams 51.70..52.05, slats seated on the beams to 52.30 m.
COL_Z0=PH_BASE; COL_Z1=51.70; BEAM_Z=51.875
for cx in (-PHX/2-1.0,PHX/2+1.0):
    for cy in (-PHY/2-1.0,PHY/2+1.0):
        box("DarkMetal",0.35,0.35,COL_Z1-COL_Z0,(cx,cy,(COL_Z0+COL_Z1)/2),DARK)
box("DarkMetal",PHX+2.4,0.4,0.35,(0,-PHY/2-1.0,BEAM_Z),DARK); box("DarkMetal",PHX+2.4,0.4,0.35,(0,PHY/2+1.0,BEAM_Z),DARK)
# R4a fix 6: E/W perimeter beams trimmed to depth PHY+1.6 so they butt between
# the N/S beams instead of fouling their ends.
box("DarkMetal",0.4,PHY+1.6,0.35,(-PHX/2-1.0,0,BEAM_Z),DARK); box("DarkMetal",0.4,PHY+1.6,0.35,(PHX/2+1.0,0,BEAM_Z),DARK)
# Slats seated ON TOP of the beams: bottom 52.05, height 0.25, center 52.175
slat=add("solid.box",{"width":F(PHX+2.0),"depth":F(0.35),"height":F(0.25),"center":V3((0,-PHY/2-0.8,52.175))})
emit("DarkMetal",lin_array(slat,16,(0,(PHY+1.6)/15,0)),DARK,"pergola_slat")

# 6) Merge buckets -> viewport outputs
def merge_tree(geos):
    level=list(geos)
    while len(level)>1:
        nxt=[]
        for i in range(0,len(level)-1,2):
            m=add("transform.merge"); wire(level[i],"geometry",m,"a"); wire(level[i+1],"geometry",m,"b"); nxt.append(m)
        if len(level)%2: nxt.append(level[-1])
        level=nxt
    return level[0]
for name,geos in BUCKETS.items():
    if not geos: continue
    g=merge_tree(geos); r,gg,b=COLORS[name]
    vp=add("output.viewport",{"name":S(name),"layer":S("SOM287"),"r":I(r),"g":I(gg),"b":I(b)})
    wire(g,"geometry",vp,"geometry")

# 7) Write + eval/inspect/render
doc={"version":"1.0","name":"som-28and7","description":"SOM 28&7 Chelsea tower R4a: 12 stories + setback penthouse, fluted black-glazed terracotta grid, mitered swept scalloped spandrel bands (arch.sweep_profile, closed, all 4 facades), translucent low-E glass (material.pbr opacity 0.42) revealing inset interior concrete slabs + warm glow core, bronze mullions/canopy, double-height ground floor, grounded pergola canopy; all pier/eave/canopy/guardrail/pergola joints clipped clean; 30.5x24.4m, ~52.3m total","nodes":nodes,"wires":wires}
OUT.mkdir(parents=True,exist_ok=True)
bp=OUT/"som.blueprint.json"; bp.write_text(json.dumps(doc),encoding="utf-8")
kinds={}
for n in nodes: kinds[n["kind"]]=kinds.get(n["kind"],0)+1
print(f"blueprint: {bp} nodes={len(nodes)} wires={len(wires)}")
print("kinds:",kinds); print("parts:",{k:len(v) for k,v in BUCKETS.items()})
def run(args,label):
    p=subprocess.run([str(EXE)]+args,capture_output=True,text=True)
    print(f"--- {label} rc={p.returncode}"); print((p.stdout or "")[:1200])
    if p.returncode!=0:
        print((p.stderr or "")[:2400]); raise SystemExit(f"{label} failed rc={p.returncode}")
    return p.stdout or ""
obj=OUT/"som.obj"; step=OUT/"som.step"
ev=run(["eval",str(bp),"--out-obj",str(obj),"--out-step",str(step),"--json"],"eval")
try:
    d=json.loads(ev)
    errs=[x for x in (d.get("diagnostics") or []) if isinstance(x,dict) and x.get("severity") in ("error","Error")]
    print(f"EVAL ok={d.get('ok')} meshes={d.get('mesh_count')} tris={d.get('triangle_count')} diagnostics={len(d.get('diagnostics') or [])} errors={len(errs)}")
    if errs or d.get("ok") is False: raise SystemExit(f"eval errors: {errs[:3]}")
except SystemExit: raise
except Exception as e: print(f"eval parse note: {e}")
# exact PBR metadata in blueprint graph
for want in (("material.pbr",0.42),("material.pbr",0.22),("material.pbr",0.26)):
    hits=[n for n in nodes if n["kind"]==want[0] and abs(n["params"].get("roughness",{}).get("value",-1)-(0.08 if want[1]==0.42 else want[1]))<1e-9]
    print(f"PBR roughness={0.08 if want[1]==0.42 else want[1]} nodes={len(hits)}")
assert any(n["kind"]=="arch.sweep_profile" and n["params"]["closed_path"]["value"] is True for n in nodes), "no closed sweep_profile"
glass=[n for n in nodes if n["kind"]=="material.pbr" and n["params"].get("opacity",{}).get("value")==0.42]
assert glass and all(n["params"]["r"]["value"]==128 and n["params"]["g"]["value"]==176 and n["params"]["b"]["value"]==204 and n["params"]["metalness"]["value"]==0.12 for n in glass)
print(f"SWEEP closed nodes={sum(1 for n in nodes if n['kind']=='arch.sweep_profile')} GLASS_PBR opacity0.42 nodes={len(glass)}")
ins=run(["inspect",str(obj),"--sections","3,14,26,38,48","--json"],"inspect")
try:
    d=json.loads(ins); bb=d.get("bbox") or {}
    print(f"INSPECT bbox min={bb.get('min')} max={bb.get('max')} size={bb.get('size')} meshes={d.get('mesh_count')} tris={d.get('triangle_count')}")
except Exception as e: print(f"inspect parse note: {e}")
# CLI flags: --views 4view is the quad view; --views persp is perspective alias.
run(["render",str(obj),"--out",str(OUT/"som_r3_hero.png"),"--width","1280","--height","960","--views","4view","--bg","light","--mode","shaded","--json"],"render r3 hero quad")
run(["render",str(obj),"--out",str(OUT/"som_r3_persp.png"),"--width","1280","--height","960","--views","persp","--bg","light","--mode","shaded","--json"],"render r3 persp")
run(["render",str(obj),"--out",str(OUT/"som_r3_technical.png"),"--width","1280","--height","960","--views","persp","--bg","light","--mode","technical","--json"],"render r3 technical")
for f in (obj,OUT/"som.mtl",step,OUT/"som_r3_hero.png",OUT/"som_r3_persp.png",OUT/"som_r3_technical.png"):
    if f.exists() and f.stat().st_size>0: print(f"OK {f.name} {f.stat().st_size} bytes")
    else: print(f"MISSING/EMPTY {f.name}"); sys.exit(1)
print("DONE som-28and7")
