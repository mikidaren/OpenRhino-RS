#!/usr/bin/env python3
"""Generate synthetic, independently authored architectural evidence DXFs."""
import json
from pathlib import Path
import ezdxf
from ezdxf import options, units

def generate(root, name, version, encoding):
    options.write_fixed_meta_data_for_testing = True
    doc = ezdxf.new(version)
    doc.units=units.MM
    doc.encoding=encoding
    if encoding!="utf-8":
        doc.header["$DWGCODEPAGE"]="ANSI_936" if encoding=="gbk" else "ANSI_1252"
    doc.layers.new("Drawing")
    m=doc.modelspace()
    fixture={"encoding":encoding,"grid":[],"tables":[],"elevations":[],"notes":[]}
    def line(a,b):return m.add_line(a,b,dxfattribs={"layer":"Drawing"}).dxf.handle
    def label(p,text,mt=False):
        return (m.add_mtext(text,dxfattribs={"insert":p,"char_height":40,"layer":"Drawing"}) if mt else
                m.add_text(text,dxfattribs={"insert":p,"height":40,"layer":"Drawing"})).dxf.handle
    def rot(x,y,ox,oy):return (ox+.8*x-.6*y,oy+.6*x+.8*y,0)
    grid=lambda x,y:rot(x,y,120000,-34500)
    for i,x in enumerate([0,2000,4000]):
        fixture["grid"].append({"line":line(grid(x,-300),grid(x,6300)),"label":label(grid(x,-400),"ABC"[i])})
    for i,y in enumerate([0,2000,4000,6000]):
        fixture["grid"].append({"line":line(grid(-300,y),grid(4300,y)),"label":label(grid(-400,y),str(i+1))})
    zh=encoding!="cp1252"
    for k,data in enumerate([
        [["编号","宽度","高度"] if zh else ["ID","Width","Height"],["D01","900","2100"],["W02","1200","2400"]],
        [["柱号","宽度","高度"] if zh else ["Column","Width","Depth"],["C01","450","600"],["C02","500","700"]],
    ]):
        xy=lambda x,y:rot(x,y,139000+k*8000,-34500)
        boundaries=[line(xy(i*650,0),xy(i*650,1800)) for i in range(4)]
        boundaries += [line(xy(0,i*600),xy(1950,i*600)) for i in range(4)]
        cells=[]
        for r,row in enumerate(data):
            for c,v in enumerate(row):
                cells.append({"row":r,"column":c,"label":label(xy((c+.5)*650,(r+.5)*600),v),"value":v})
        fixture["tables"].append({"boundary_lines":boundaries,"cells":cells})
    for i,(s,e) in enumerate([("±0.000",0.),("+3.250",3.25),("-0.125",-.125)]):
        x,y=161000+i*1200,-34000
        p=[(x,y,0),(x+120,y-120,0),(x+240,y,0)]
        fixture["elevations"].append({"marker":[line(p[j],p[(j+1)%3]) for j in range(3)],
                                      "label":label((x+120,y+40,0),s),"nominal":e})
    line((164000,-37000,0),(165000,-36500,0))
    line((164000,-37500,0),(165000,-37500,0))
    notes=["楼层标高" if zh else "Café façade",
           "门窗编号" if zh else "Étage",
           r"{\fArial|b0;楼层\P+3.250}" if zh else r"{\fArial|b0;Étage\P+3.250}",
           "%%c25 %%d %%p0.000",r"\M+5B2E2"]
    for i,s in enumerate(notes):
        fixture["notes"].append({"label":label((166000+i*500,-38500,0),s,i==2),"raw":s})
    doc.saveas(root/f"architecture-{name}.dxf",encoding=encoding)
    (root/f"architecture-{name}.json").write_text(json.dumps(fixture,ensure_ascii=False,indent=2)+"\n",encoding="utf-8")

if __name__=="__main__":
    import sys
    root=Path(sys.argv[1]) if len(sys.argv)>1 else Path(__file__).parent
    root.mkdir(parents=True,exist_ok=True)
    for args in [("gbk","R2000","gbk"),("cp1252","R2000","cp1252"),("utf8","R2013","utf-8")]:
        generate(root,*args)
