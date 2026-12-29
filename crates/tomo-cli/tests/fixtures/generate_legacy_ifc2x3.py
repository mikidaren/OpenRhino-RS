"""Generic IFC2X3 synthetic fixture, generated independently of TOMO's writer.
Requires IfcOpenShell only as a test/oracle tool. No customer data.
buildingSMART TC1: IfcDoorStyle, IfcWindowStyle, IfcWallStandardCase, IfcElementQuantity.
"""
from pathlib import Path
import json, math, collections, hashlib
import ifcopenshell as ifc
import ifcopenshell.geom
import ifcopenshell.validate
from ifcopenshell.util.shape import get_volume, get_vertices, get_faces
f=ifc.file(schema="IFC2X3")
seq=0
def guid():
    global seq
    seq += 1
    return ifc.guid.compress(f"{seq:032x}")
def c(type,*args,**kw): return f.create_entity(type,*args,**kw)
person=c("IfcPerson",FamilyName="Fixture",GivenName="Synthetic")
org=c("IfcOrganization",Name="Synthetic Fixture Organization")
actor=c("IfcPersonAndOrganization",ThePerson=person,TheOrganization=org)
app=c("IfcApplication",ApplicationDeveloper=org,Version="1.0",ApplicationFullName="Independent IFC2X3 test authoring",ApplicationIdentifier="FIXTURE")
history=c("IfcOwnerHistory",OwningUser=actor,OwningApplication=app,ChangeAction="ADDED",CreationDate=1690000000)
def root(type,name,**kwargs): return c(type,GlobalId=guid(),OwnerHistory=history,Name=name,**kwargs)
def point(*args): return c("IfcCartesianPoint",Coordinates=tuple(float(x) for x in args))
def direction(*args): return c("IfcDirection",DirectionRatios=tuple(float(x) for x in args))
def frame(x=0,y=0,z=0): return c("IfcAxis2Placement3D",Location=point(x,y,z),Axis=direction(0,0,1),RefDirection=direction(1,0,0))
def lp(parent,x=0,y=0,z=0): return c("IfcLocalPlacement",PlacementRelTo=parent,RelativePlacement=frame(x,y,z))
unit_assign=c("IfcUnitAssignment",Units=[c("IfcSIUnit",UnitType=typ,Name=name) for typ,name in [("LENGTHUNIT","METRE"),("AREAUNIT","SQUARE_METRE"),("VOLUMEUNIT","CUBIC_METRE"),("PLANEANGLEUNIT","RADIAN")]])
ctx=c("IfcGeometricRepresentationContext",ContextType="Model",CoordinateSpaceDimension=3,Precision=1e-8,WorldCoordinateSystem=frame())
p=root("IfcProject","Generic building",RepresentationContexts=[ctx],UnitsInContext=unit_assign)
site=root("IfcSite","Site",ObjectPlacement=lp(None),CompositionType="ELEMENT")
building=root("IfcBuilding","Building",ObjectPlacement=lp(site.ObjectPlacement),CompositionType="ELEMENT")
storey=root("IfcBuildingStorey","Level 0",ObjectPlacement=lp(building.ObjectPlacement),CompositionType="ELEMENT",Elevation=0.)
for a,b in [(p,site),(site,building),(building,storey)]: root("IfcRelAggregates","Hierarchy",RelatingObject=a,RelatedObjects=[b])
def body(w,t,h,axis=False):
    pos=c("IfcAxis2Placement2D",Location=point(w/2,t/2))
    profile=c("IfcRectangleProfileDef",ProfileType="AREA",Position=pos,XDim=w,YDim=t)
    solid=c("IfcExtrudedAreaSolid",SweptArea=profile,Position=frame(),ExtrudedDirection=direction(0,0,1),Depth=h)
    b=c("IfcShapeRepresentation",ContextOfItems=ctx,RepresentationIdentifier="Body",RepresentationType="SweptSolid",Items=[solid])
    reps=[b]
    if axis:
        line=c("IfcPolyline",Points=[point(0,0,0),point(w,0,0)])
        reps.append(c("IfcShapeRepresentation",ContextOfItems=ctx,RepresentationIdentifier="Axis",RepresentationType="Curve3D",Items=[line]))
    return c("IfcProductDefinitionShape",Representations=reps)
def properties(obj,name,**values):
    props=[c("IfcPropertySingleValue",Name=k,NominalValue=c("IfcBoolean",bool(v)) if isinstance(v,bool) else c("IfcLabel",str(v))) for k,v in values.items()]
    ps=root("IfcPropertySet",name,HasProperties=props)
    root("IfcRelDefinesByProperties",name+" relation",RelatedObjects=[obj],RelatingPropertyDefinition=ps)
    return ps
def quantities(obj,values):
    qs=[]
    for typ,name,val in values:
        qs.append(c("IfcQuantity"+typ,Name=name,**{typ+"Value":float(val)}))
    q=root("IfcElementQuantity","BaseQuantities",Quantities=qs)
    root("IfcRelDefinesByProperties","BaseQuantities relation",RelatedObjects=[obj],RelatingPropertyDefinition=q)
mat=c("IfcMaterial",Name="Generic masonry")
layer=c("IfcMaterialLayer",Material=mat,LayerThickness=.2)
layers=c("IfcMaterialLayerSet",MaterialLayers=[layer],LayerSetName="Masonry 200")
products=[]; openings=[]; expected={}
door_type=root("IfcDoorStyle","Generic single swing",ConstructionType="WOOD",OperationType="SINGLE_SWING_LEFT",ParameterTakesPrecedence=False,Sizeable=True)
window_type=root("IfcWindowStyle","Generic single panel",ConstructionType="ALUMINIUM",OperationType="SINGLE_PANEL",ParameterTakesPrecedence=False,Sizeable=True)
doors=[]; windows=[]
for i in range(2):
    wall=root("IfcWallStandardCase",f"Wall {i+1}",ObjectPlacement=lp(storey.ObjectPlacement,0,5*i,0),Representation=body(5,.2,3,True))
    products.append(wall)
    usage=c("IfcMaterialLayerSetUsage",ForLayerSet=layers,LayerSetDirection="AXIS2",DirectionSense="POSITIVE",OffsetFromReferenceLine=0.)
    root("IfcRelAssociatesMaterial","Wall layer usage",RelatedObjects=[wall],RelatingMaterial=usage)
    properties(wall,"Pset_WallCommon",Reference=f"W-{i+1:02}",LoadBearing=True,IsExternal=True)
    properties(wall,"Pset_IndependentFixture",Finish="Generic")
    quantities(wall,[("Length","Length",5),("Length","Width",.2),("Area","GrossSideArea",15),("Volume","GrossVolume",3),("Volume","NetVolume",2.4),("Count","FixtureCount",2)])
    for kind,loc,w,h,z,arr,type_entity in [("Door",.5,1,2,0,doors,door_type),("Window",3,1,1,1,windows,window_type)]:
        opening=root("IfcOpeningElement",f"{kind} opening {i+1}",ObjectPlacement=lp(wall.ObjectPlacement,loc,0,z),Representation=body(w,.2,h))
        openings.append(opening)
        root("IfcRelVoidsElement","Cutout",RelatingBuildingElement=wall,RelatedOpeningElement=opening)
        leaf=root("Ifc"+kind,f"{kind} {i+1}",ObjectPlacement=lp(opening.ObjectPlacement,0,.05,0),Representation=body(w,.1,h),OverallHeight=h,OverallWidth=w)
        products.append(leaf); arr.append(leaf)
        root("IfcRelFillsElement","Fill",RelatingOpeningElement=opening,RelatedBuildingElement=leaf)
        properties(leaf,"Pset_"+kind+"Common",Reference=f"{kind}-{i+1}",IsExternal=True)
        properties(leaf,"Pset_IndependentFixture",Finish="Generic")
        quantities(leaf,[("Length","Width",w),("Length","Height",h),("Area","Area",w*h),("Volume","Volume",w*h*.1)])
        expected[leaf.Name]=w*h*.1
        expected[opening.Name]=w*h*.2
    expected[wall.Name]=2.4
root("IfcRelContainedInSpatialStructure","Storey products",RelatedElements=products,RelatingStructure=storey)
root("IfcRelDefinesByType","Typed doors",RelatedObjects=doors,RelatingType=door_type)
root("IfcRelDefinesByType","Typed windows",RelatedObjects=windows,RelatingType=window_type)
# Preserve the original fixture's fixed timestamp; IFC row IDs and GUIDs are deterministic.
def generate(out_dir):
    import ifcopenshell.util.unit
    out_dir.mkdir(parents=True, exist_ok=True)
    f.header.file_name.time_stamp="2026-12-29T10:42:23"
    base=out_dir/"generic-legacy-two-walls-openings.ifc"
    f.write(str(base))
    # Length conversion changes every IFC length-typed value, including rectangle
    # profile dimensions, LocalPlacement points, door/window dimensions, material
    # thickness, LENGTH quantities, and context precision. SI area and volume units
    # and source quantity values remain square metres and cubic metres.
    mm=ifcopenshell.util.unit.convert_file_length_units(f,"MILLIMETER")
    mm.header.file_name.time_stamp="2026-12-29T10:42:23"
    mm.write(str(out_dir/"generic-legacy-two-walls-openings-mm.ifc"))
    for path in (base,out_dir/"generic-legacy-two-walls-openings-mm.ifc"):
        print(path.name,path.stat().st_size,hashlib.sha256(path.read_bytes()).hexdigest())
if __name__=="__main__":
    import argparse
    parser=argparse.ArgumentParser()
    parser.add_argument("--out",type=Path,required=True)
    generate(parser.parse_args().out)
