"""Derive small generic lint negatives from the repository's independent public CAD fixtures.
Each mutation has one primary, reproducible defect. No customer data.
"""
import argparse
import re
from pathlib import Path

def replace_one(source, old, new):
    assert source.count(old)==1,old
    return source.replace(old,new,1)

def generate(base, out):
    two=(base/"two-products.ifc").read_text()
    wall=(base/"doorway-void.ifc").read_text()
    # Replace the first actual body representation with a true 2D polyline.
    # The old unreferenced geometric records are harmless and do not constitute
    # a Body belonging to the remaining Slab product.
    axis=replace_one(two,"#64=IFCSHAPEREPRESENTATION(#14,'Body','Brep',(#63));",
        "#64=IFCSHAPEREPRESENTATION(#14,'Axis','Curve2D',(#402));\n"
        "#400=IFCCARTESIANPOINT((0.,0.));\n#401=IFCCARTESIANPOINT((4.,0.));\n"
        "#402=IFCPOLYLINE((#400,#401));")
    # A perfectly closed Member is reclassified from the independent roof
    # and loses only spatial containment, not its geometry.
    orphan=replace_one(two,"#76=IFCROOF(","#76=IFCMEMBER(")
    orphan=replace_one(orphan,"#88=IFCRELCONTAINEDINSPATIALSTRUCTURE('2pcdXQk9zPlfve7KI5ZBZx',$,$,$,(#76),#4);\n","")
    # A true dangling reference, not just an overly restrictive importer.
    broken_opening=replace_one(wall,"$,$,$,#33,#34);","$,$,$,#33,#999999);")
    no_unit=replace_one(two,"#9=IFCUNITASSIGNMENT((#8,#6,#7,#5));","#9=IFCUNITASSIGNMENT((#8,#6,#7));")
    # Keep the declared CLOSED SHELL but remove one actual planar face.
    open_shell=replace_one(two,"#62=IFCCLOSEDSHELL((#46,#49,#52,#55,#58,#61));","#62=IFCCLOSEDSHELL((#46,#49,#52,#55,#58));")
    cycle=replace_one(wall,"#22=IFCLOCALPLACEMENT($,#21);","#22=IFCLOCALPLACEMENT(#32,#21);")
    fixtures={"axis-only.ifc":axis,"orphan-member.ifc":orphan,"bad-opening-relation.ifc":broken_opening,
              "missing-length-unit.ifc":no_unit,"unclosed-shell.ifc":open_shell,"placement-cycle.ifc":cycle}
    out.mkdir(parents=True,exist_ok=True)
    for name,data in fixtures.items():
        # The source timestamps and every other original authored field retain their exact value.
        (out/name).write_bytes(data.encode("ascii"))
if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("--base",type=Path,required=True)
    p.add_argument("--out",type=Path,required=True)
    a=p.parse_args()
    generate(a.base,a.out)
