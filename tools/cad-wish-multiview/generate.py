#!/usr/bin/env python3
"""Author synthetic multiview R2013 DXF; never read a real project's file."""
import argparse
from importlib.metadata import version
from pathlib import Path
import ezdxf

# Geometry input only. Hand-written expected semantics are in expected.json.
UNITS={"mm":(4,.001),"cm":(5,.01),"m":(6,1.),"ft":(2,.3048),"in":(1,.0254),"unknown":(0,.001)}
CASES=(
 ("mm-print-decoy","mm","clean",0.),("cm-local-missing","cm","missing",0.),
 ("m-cross-view-conflict","m","conflict",0.),("ft-clean","ft","imperial",0.),
 ("in-clean","in","imperial",0.),("mm-absolute-base","mm","clean",42.),
 ("m-display-dimension-conflict","m","dimension",0.),("mm-wrong-building","mm","other",0.),
 ("unitless-only-printed-scale","unknown","unitless",0.),
)

def build(unit,variant,base):
    code,scale=UNITS[unit]
    doc=ezdxf.new("R2013")
    doc.units=code
    doc.header["$MEASUREMENT"]=0 if unit in {"ft","in"} else 1
    for lay in ("A-WALL","A-LEVEL-GUIDE","A-TITLE","A-DIMS","A-NOTES","P-PRINT"):
        doc.layers.new(lay)
    model=doc.modelspace()
    paper=doc.layout("Layout1")
    paper.page_setup(size=(297,210),units="mm")
    def tag(e,h):
        assert doc.entitydb.reset_handle(e,h),h
        return e
    def xy(x,y):return x/scale,y/scale
    def h(k,n):return f"{int(k,16)+n:X}"
    def line(k,a,b,layer):
        return tag(model.add_line(a,b,dxfattribs={"layer":layer}),k)
    def text(space,k,p,value,layer,height):
        return tag(space.add_text(value,dxfattribs={"insert":p,"height":height,"layer":layer}),k)
    def note(k,p,value,layer="A-NOTES",height=.15):
        return text(model,k,xy(*p),value,layer,height/scale)
    def frame(k,x,y,w,hgt):
        pts=[xy(x,y),xy(x+w,y),xy(x+w,y+hgt),xy(x,y+hgt)]
        for j in range(4):line(h(k,1+j),pts[j],pts[(j+1)%4],"A-WALL")
    def dim(k,p,q,ext,label):
        d=model.add_aligned_dim(xy(*p),xy(*q),ext/scale,text=label,dxfattribs={"layer":"A-DIMS"})
        tag(d.dimension,k)
        d.render() # real DIMENSION + its generated anonymous symbol block
    imperial=variant=="imperial"
    w,depth,upper,roof=(12.192,7.9248,3.2004,6.4008) if imperial else (12.,8.,3.2,6.4)
    for i,k in enumerate(("A100","A200")):
        x=i*18.
        frame(k,x,0,w,depth)
        note(k,(x+w*.42,-.35),("GROUND" if not i else "SECOND")+" FLOOR PLAN | BUILDING A","A-TITLE")
        note(h(k,5),(x+w*.4,.35),f"L0{i+1}")
        note(h(k,6),(x+w*.35,.7),"SHEET PRINT SCALE "+("1/8\"=1'-0\"" if imperial else "1:100"))
        dim(h(k,16),(x,0),(x+w,0),.42,
            "40'-0\"" if imperial else "<>" if variant=="unitless" else "12000 mm")
    for i,k in enumerate(("B100","B200")):
        x,y=i*18.,-18.-i*.35
        frame(k,x,y,w,roof)
        note(k,(x+w*.4,y-.4),("SOUTH" if i else "NORTH")+" ELEVATION | BUILDING "+
             ("B" if i and variant=="other" else "A"),"A-TITLE")
        delta=upper+(.4 if i and variant=="conflict" else 0.)
        u=lambda v:f"+{v*1000:.1f} mm" if unit=="mm" and not i else f"+{v*100:.2f} cm" if unit=="cm" else f"+{v:.4f} m"
        base_label="±0'-0\"" if imperial else "0" if variant=="unitless" else u(base)
        top_label="+10'-6\"" if imperial else "3200" if variant=="unitless" else u(base+delta)
        for slot,z,level,label in ((5,0.,"L01",base_label),(7,delta,"L02",top_label)):
            line(h(k,slot),xy(x-.55,y+z),xy(x+w+.55,y+z),"A-LEVEL-GUIDE")
            if not (i and variant=="missing" and level=="L02"):
                note(h(k,slot+1),(x-.52,y+z+.04),f"{level} {'標高' if unit=='cm' else 'DATUM'} {label}")
        dim(h(k,16),(x,y),(x,y+delta),.9,"+10'-6\"" if imperial else
            "3.60 m" if i and variant=="dimension" else "<>" if variant=="unitless" else f"{delta:.3f} m")
    # A real paperspace viewport and plausible false level must stay non-authoritative.
    tag(paper.add_viewport(center=(120,75),size=(120,65),view_center_point=(0,0),
                          view_height=6.5/scale,dxfattribs={"layer":"P-PRINT"}),"C001")
    for idx,value in enumerate(("SOUTH ELEVATION | BUILDING A","PRINT SCALE 1:100","L02 DATUM +9.900 m"),2):
        text(paper,f"C00{idx}",(90,25+5*idx),value,"P-PRINT",2.5)
    return doc

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out",type=Path)
    args=parser.parse_args()
    assert version("ezdxf")=="1.4.5"
    args.out.mkdir(parents=True,exist_ok=True)
    for name,*spec in CASES:
        p=args.out/(name+".dxf")
        assert not p.exists(),f"Not overwriting {p.name}"
        build(*spec).saveas(p)
        d=ezdxf.readfile(p)
        audit=d.audit()
        assert not audit.errors and not audit.fixes,(name,audit.errors,audit.fixes)
        assert len(d.modelspace().query("DIMENSION"))==4
        assert any(e.dxf.handle=="C001" for e in d.layout("Layout1").query("VIEWPORT"))
        print(p.name)
