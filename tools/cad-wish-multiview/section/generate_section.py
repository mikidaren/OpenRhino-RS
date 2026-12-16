#!/usr/bin/env python3
"""Append two genuine section fixtures without altering any frozen base DXF."""
import argparse
from pathlib import Path
import sys

sys.path.insert(0,str(Path(__file__).resolve().parent.parent))
from generate import build, ezdxf, version

NAMES=("section-aa-equivalent","section-aa-qualified-conflict")


def create():
    # This reconstructs the normal 4-view sheet in memory, not the frozen
    # prior output files. New evidence has a disjoint group5 namespace.
    doc=build("mm","clean",0.)
    model=doc.modelspace()
    doc.layers.new("A-SECTION-CUT")
    doc.layers.new("A-SECTION")
    doc.layers.new("A-SECTION-POCHE")
    def put(e,h):
        assert doc.entitydb.reset_handle(e,h),h
        return e
    def line(h,a,b,layer):
        return put(model.add_line(a,b,dxfattribs={"layer":layer}),h)
    def text(h,p,s,layer):
        return put(model.add_text(s,dxfattribs={"layer":layer,"insert":p,"height":150}),h)
    for floor,x in ((0,0),(1,18000)):
        k=0xD100+floor*0x100
        H=lambda n:f"{k+n:X}"
        # Conventional cutting-plane line with two same-facing arrowheads
        # (real closed DXF SOLID triangles), and A at BOTH ends.
        y=4000
        line(H(1),(x-850,y),(x+12850,y),"A-SECTION-CUT")
        for idx,xx in enumerate((x-650,x+12650),2):
            points=[(xx-150,y),(xx+150,y),(xx,y+325),(xx,y+325)]
            put(model.add_solid(points,dxfattribs={"layer":"A-SECTION-CUT"}),H(idx))
            text(H(idx+2),(xx+230,y+50),"A","A-SECTION-CUT")

    # A genuine cut: the outline is deliberately just as wide/high as both
    # elevations, but two pairs of actual floor-intersection and poche lines
    # are visible inside; matching by the similar footprint remains invalid.
    x,y,w=36000,-18000,12000
    pts=((x,y),(x+w,y),(x+w,y+6400),(x,y+6400))
    for i in range(4):line(f"{0xE003+i:X}",pts[i],pts[(i+1)%4],"A-SECTION")
    for start,z in ((0xE007,950),(0xE009,3200)):
        line(f"{start:X}",(x+300,y+z),(x+w-300,y+z),"A-SECTION")
        line(f"{start+1:X}",(x+300,y+z-180),(x+w-300,y+z-180),"A-SECTION-POCHE")
    text("E001",(x+5000,y-500),"SECTION A-A | BUILDING A","A-TITLE")
    opposing=text("E002",(x+5000,y-760),"剖面图 A-A | BUILDING A","A-TITLE")
    for line_id,text_id,z,label in (
        ("E021","E022",0,"L01 DATUM +0 mm"),
        ("E031","E032",3200,"L02 DATUM +3.200 m"),
    ):
        line(line_id,(x-520,y+z),(x+w+520,y+z),"A-LEVEL-GUIDE")
        text(text_id,(x-500,y+z+40),label,"A-NOTES")
    d=model.add_aligned_dim((x,y),(x,y+3200),1000,text="3200 mm",dxfattribs={"layer":"A-DIMS"})
    put(d.dimension,"E040");d.render()
    return doc,opposing

if __name__=="__main__":
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument("out",type=Path)
    args=ap.parse_args();args.out.mkdir(parents=True,exist_ok=True)
    assert version("ezdxf")=="1.4.5"
    doc,opposing=create()
    records=[]
    for name in NAMES:
        p=args.out/(name+".dxf");assert not p.exists()
        if name==NAMES[1]:opposing.dxf.text="剖面图 A-A | BUILDING B"
        doc.saveas(p)
        d=ezdxf.readfile(p);a=d.audit()
        assert not a.errors and not a.fixes,(name,a.errors,a.fixes)
        assert len(d.modelspace().query("DIMENSION"))==5
        assert len(d.modelspace().query("SOLID"))==4
        records.append({e.dxf.handle:(e.dxftype(),e.dxf.all_existing_dxf_attribs())
                        for space in (d.modelspace(),d.layout("Layout1")) for e in space})
        print(p.name)
    a,b=records
    assert tuple(a)==tuple(b)
    assert [k for k in a if a[k]!=b[k]]==["E002"]
    assert {key for key,val in a["E002"][1].items() if b["E002"][1][key]!=val}=={"text"}
    print("Only source E002 group 1 (qualified title text) changes between the two actual sheets.")
