//! Named JSON v2 records, read directly into canonical kernel geometry.
//! Each remote record is type-checked against its real Rust constructor.
//! Unit tests fence all enum variants and compare against the old strict
//! shape oracle. No raw/canonical JSON Value trees are materialized here.
use super::super::*;
use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use serde::{
    de::{self, DeserializeOwned, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer,
};
use std::{fmt, marker::PhantomData};
use tomo_geom::{Plane, Vec3};

// Serde struct derives ordinarily accept positional arrays. Force only
// the *current* named record through map access; child adapters enforce
// their own map vs sequence shapes and retain duplicate-key visibility.
struct Object<D>(D);
impl<'de, D: Deserializer<'de>> Deserializer<'de> for Object<D> {
    type Error = D::Error;
    fn deserialize_any<V: Visitor<'de>>(self, v: V) -> Result<V::Value, D::Error> {
        self.0.deserialize_map(v)
    }
    serde::forward_to_deserialize_any! {bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
    option unit unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any}
}
macro_rules! readers {
    ($($vis:vis $name:ident:$wire:ident=>$ty:ty),+ $(,)?)=>{$(
        $vis fn $name<'de,D:Deserializer<'de>>(input:D)->Result<$ty,D::Error>{
            $wire::deserialize(Object(input))
        }
    )+}
}
fn text_enum<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<T, D::Error> {
    struct OnlyText<T>(PhantomData<T>);
    impl<'de, T: DeserializeOwned> Visitor<'de> for OnlyText<T> {
        type Value = T;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("enum string")
        }
        fn visit_str<E: de::Error>(self, s: &str) -> Result<T, E> {
            T::deserialize(de::value::StrDeserializer::<E>::new(s))
        }
    }
    // Canonical unit enums encode as text, not {"variant": null}.
    d.deserialize_str(OnlyText(PhantomData))
}
// A tagged SubD cage class carries explicit native crease data; retain
// the existing canonical string-only B-Rep schema and record validation.
fn subd_crease<'de, D:Deserializer<'de>>(d:D)->Result<SubdCreaseV2,D::Error>{
    SubdCreaseV2::deserialize(Object(d))
}
fn subd_creases<'de,D:Deserializer<'de>>(d:D)->Result<Vec<SubdCreaseV2>,D::Error>{
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Via(#[serde(deserialize_with="subd_crease")] SubdCreaseV2);
    struct List;
    impl<'de> Visitor<'de> for List {
        type Value=Vec<SubdCreaseV2>;
        fn expecting(&self,f:&mut fmt::Formatter<'_>)->fmt::Result { f.write_str("native crease records") }
        fn visit_seq<A:SeqAccess<'de>>(self,mut a:A)->Result<Self::Value,A::Error>{
            let mut values=Vec::new();
            while let Some(Via(row))=a.next_element()? { values.push(row); }
            Ok(values)
        }
    }
    d.deserialize_seq(List)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubdMetaWire {
    #[serde(deserialize_with="text_enum")]
    mode: SubdDisplayModeV2,
    #[serde(deserialize_with="subd_creases")]
    creases: Vec<SubdCreaseV2>,
}
fn body_schema<'de,D:Deserializer<'de>>(d:D)->Result<BrepSchemaV2,D::Error>{
    struct Schema;
    impl<'de> Visitor<'de> for Schema{
        type Value=BrepSchemaV2;
        fn expecting(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {
            f.write_str("tomo.brep/2 string or named native cage/section schema")
        }
        fn visit_str<E:de::Error>(self,s:&str)->Result<Self::Value,E>{
            if s=="tomo.brep/2"{Ok(BrepSchemaV2::V2)}
            else{Err(E::custom("unknown body schema"))}
        }
        fn visit_map<A:MapAccess<'de>>(self,mut m:A)->Result<Self::Value,A::Error>{
            #[derive(Deserialize)]
            #[serde(transparent)]
            struct Named(#[serde(deserialize_with="named_meta")] SubdMetaWire);
            fn named_meta<'de,D:Deserializer<'de>>(d:D)->Result<SubdMetaWire,D::Error>{
                SubdMetaWire::deserialize(Object(d))
            }
            #[derive(Deserialize)]
            #[serde(transparent)]
            struct Section(#[serde(deserialize_with="section_meta")] CayleySectionSweepV2);
            fn section_meta<'de,D:Deserializer<'de>>(d:D)->Result<CayleySectionSweepV2,D::Error>{
                CayleySectionSweepV2::deserialize(Object(d))
            }
            let key=m.next_key::<String>()?.ok_or_else(||de::Error::custom("missing body schema tag"))?;
            let value = match key.as_str() {
                "tomo.subd/1" => {
                    let Named(meta)=m.next_value()?;
                    BrepSchemaV2::SubD(SubdCageMetaV2{mode:meta.mode,creases:meta.creases})
                }
                "tomo.brep.cayley-section/1" => {
                    let Section(meta)=m.next_value()?;
                    BrepSchemaV2::CayleySectionSweep(meta)
                }
                _ => return Err(de::Error::custom("unknown body schema tag")),
            };
            if m.next_key::<String>()?.is_some(){return Err(de::Error::custom("duplicate body schema tag"));}
            Ok(value)
        }
    }
    d.deserialize_any(Schema)
}

fn required_option<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}
pub(in crate::brep::v2) fn placement<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<RigidPlacement, D::Error> {
    RigidPlacement::try_from(frame(d)?).map_err(de::Error::custom)
}

pub(in crate::brep::v2) fn curve_points<'de, D: Deserializer<'de>>(
    input: D,
) -> Result<Vec<Vec3>, D::Error> {
    const MAX_POINTS: usize = 65_536;

    #[derive(Deserialize)]
    #[serde(transparent)]
    struct NamedPoint(#[serde(deserialize_with = "point")] Vec3);

    struct Points;
    impl<'de> Visitor<'de> for Points {
        type Value = Vec<Vec3>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("at most 65536 named three-dimensional points")
        }

        fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
            if seq.size_hint().is_some_and(|n| n > MAX_POINTS) {
                return Err(de::Error::custom("too many polyline points"));
            }
            let mut points = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(1024));
            while let Some(NamedPoint(point)) = seq.next_element()? {
                if points.len() == MAX_POINTS {
                    return Err(de::Error::custom("too many polyline points"));
                }
                points.push(point);
            }
            Ok(points)
        }
    }
    input.deserialize_seq(Points)
}

macro_rules! vectors{
    ($($name:ident:$item:ty=>$reader:literal),+ $(,)?)=>{$(
        fn $name<'de,D:Deserializer<'de>>(d:D)->Result<Vec<$item>,D::Error>{
            #[derive(Deserialize)]
            #[serde(transparent)]
            struct Via(#[serde(deserialize_with=$reader)] $item);
            struct List;
            impl<'de> Visitor<'de> for List{
                type Value=Vec<$item>;
                fn expecting(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("sequence of named model records")}
                fn visit_seq<A:SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{
                    let mut v=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(1024));
                    while let Some(Via(x))=seq.next_element()?{v.push(x);}
                    Ok(v)
                }
            }
            d.deserialize_seq(List)
        }
    )+}
}
vectors!(control_points:ControlPoint=>"control_point",weighted_uvs:WeightedUv=>"weighted_uv",
    shells:Shell=>"shell",faces:Face=>"face",loops:Loop=>"loop_record",
    coedges:Coedge=>"coedge",edges:Edge=>"edge",vertices:Vertex=>"vertex");

#[derive(Deserialize)]
#[serde(remote = "Vec3", deny_unknown_fields)]
struct PointWire {
    x: f64,
    y: f64,
    z: f64,
}

#[derive(Deserialize)]
#[serde(remote = "Plane", deny_unknown_fields)]
struct FrameWire {
    #[serde(deserialize_with = "point")]
    origin: Vec3,
    #[serde(deserialize_with = "point")]
    x_axis: Vec3,
    #[serde(deserialize_with = "point")]
    y_axis: Vec3,
    #[serde(deserialize_with = "point")]
    normal: Vec3,
}

#[derive(Deserialize)]
#[serde(remote = "ControlPoint", deny_unknown_fields)]
struct ControlWire {
    #[serde(deserialize_with = "point")]
    pos: Vec3,
    weight: f64,
}

#[derive(Deserialize)]
#[serde(remote = "NurbsCurve", deny_unknown_fields)]
struct NurbsCurveWire {
    degree: usize,
    knots: Vec<f64>,
    #[serde(deserialize_with = "control_points")]
    control_points: Vec<ControlPoint>,
    closed: bool,
}

#[derive(Deserialize)]
#[serde(remote = "NurbsSurface", deny_unknown_fields)]
struct NurbsSurfaceWire {
    degree_u: usize,
    degree_v: usize,
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    num_u: usize,
    num_v: usize,
    #[serde(deserialize_with = "control_points")]
    control_points: Vec<ControlPoint>,
}

#[derive(Deserialize)]
#[serde(remote = "ParameterRange", deny_unknown_fields)]
struct RangeWire {
    min: f64,
    max: f64,
}

#[derive(Deserialize)]
#[serde(remote = "SurfaceDomain", deny_unknown_fields)]
struct SurfaceDomainWire {
    #[serde(deserialize_with = "parameter_range")]
    u: ParameterRange,
    #[serde(deserialize_with = "parameter_range")]
    v: ParameterRange,
}

#[derive(Deserialize)]
#[serde(
    remote = "Curve3D",
    deny_unknown_fields,
    tag = "kind",
    rename_all = "snake_case"
)]
enum Curve3DWire {
    Line {
        #[serde(deserialize_with = "point")]
        start: Vec3,
        #[serde(deserialize_with = "point")]
        end: Vec3,
    },
    Arc {
        #[serde(deserialize_with = "frame")]
        frame: Plane,
        radius: f64,
        #[serde(deserialize_with = "parameter_range")]
        angles: ParameterRange,
    },
    Circle {
        #[serde(deserialize_with = "frame")]
        frame: Plane,
        radius: f64,
    },
    Ellipse {
        #[serde(deserialize_with = "frame")]
        frame: Plane,
        radius_x: f64,
        radius_y: f64,
    },
    NurbsCurve {
        #[serde(deserialize_with = "nurbs_curve")]
        curve: NurbsCurve,
    },
}

#[derive(Deserialize)]
#[serde(
    remote = "Surface3D",
    deny_unknown_fields,
    tag = "kind",
    rename_all = "snake_case"
)]
enum Surface3DWire {
    Plane {
        #[serde(deserialize_with = "frame")]
        frame: Plane,
    },
    Cylinder {
        #[serde(deserialize_with = "frame")]
        frame: Plane,
        radius: f64,
    },
    Cone {
        #[serde(deserialize_with = "frame")]
        apex_frame: Plane,
        semi_angle: f64,
    },
    Sphere {
        #[serde(deserialize_with = "frame")]
        frame: Plane,
        radius: f64,
    },
    Torus {
        #[serde(deserialize_with = "frame")]
        frame: Plane,
        major_radius: f64,
        minor_radius: f64,
    },
    ExtrudedSurface {
        #[serde(deserialize_with = "curve3")]
        profile: Curve3D,
        #[serde(deserialize_with = "point")]
        displacement: Vec3,
    },
    RevolvedSurface {
        #[serde(deserialize_with = "curve3")]
        profile: Curve3D,
        #[serde(deserialize_with = "point")]
        axis_origin: Vec3,
        #[serde(deserialize_with = "point")]
        axis_direction: Vec3,
    },
    NurbsSurface {
        #[serde(deserialize_with = "nurbs_surface")]
        surface: NurbsSurface,
    },
}

#[derive(Deserialize)]
#[serde(remote = "WeightedUv", deny_unknown_fields)]
struct WeightedUvWire {
    position: [f64; 2],
    weight: f64,
}

#[derive(Deserialize)]
#[serde(
    remote = "PCurve2D",
    deny_unknown_fields,
    tag = "kind",
    rename_all = "snake_case"
)]
enum PCurve2DWire {
    Line {
        start: [f64; 2],
        end: [f64; 2],
        #[serde(deserialize_with = "parameter_range")]
        domain: ParameterRange,
    },
    Arc {
        center: [f64; 2],
        radius: f64,
        #[serde(deserialize_with = "parameter_range")]
        angles: ParameterRange,
        reversed: bool,
    },
    NurbsCurve {
        degree: usize,
        knots: Vec<f64>,
        #[serde(deserialize_with = "weighted_uvs")]
        control_points: Vec<WeightedUv>,
        #[serde(deserialize_with = "parameter_range")]
        domain: ParameterRange,
    },
}

#[derive(Deserialize)]
#[serde(remote = "Shell", deny_unknown_fields)]
struct ShellWire {
    id: ShellId,
    #[serde(deserialize_with = "text_enum")]
    kind: ShellKind,
    faces: Vec<FaceId>,
}

#[derive(Deserialize)]
#[serde(remote = "Face", deny_unknown_fields)]
struct FaceWire {
    id: FaceId,
    #[serde(deserialize_with = "surface3")]
    surface: Surface3D,
    #[serde(deserialize_with = "surface_domain")]
    domain: SurfaceDomain,
    #[serde(deserialize_with = "text_enum")]
    orientation: Orientation,

    #[serde(deserialize_with = "required_option")]
    outer_loop: Option<LoopId>,
    inner_loops: Vec<LoopId>,
}

#[derive(Deserialize)]
#[serde(remote = "Loop", deny_unknown_fields)]
struct LoopWire {
    id: LoopId,

    coedges: Vec<CoedgeId>,
}

#[derive(Deserialize)]
#[serde(remote = "Coedge", deny_unknown_fields)]
struct CoedgeWire {
    id: CoedgeId,
    edge: EdgeId,

    #[serde(deserialize_with = "required_option")]
    twin: Option<CoedgeId>,
    #[serde(deserialize_with = "text_enum")]
    orientation: Orientation,
    #[serde(deserialize_with = "pcurve2")]
    pcurve: PCurve2D,
}

#[derive(Deserialize)]
#[serde(remote = "Edge", deny_unknown_fields)]
struct EdgeWire {
    id: EdgeId,
    start: VertexId,
    end: VertexId,
    #[serde(deserialize_with = "curve3")]
    curve: Curve3D,

    #[serde(deserialize_with = "parameter_range")]
    domain: ParameterRange,
}

#[derive(Deserialize)]
#[serde(remote = "Vertex", deny_unknown_fields)]
struct VertexWire {
    id: VertexId,
    #[serde(deserialize_with = "point")]
    position: Vec3,
}

#[derive(Deserialize)]
#[serde(remote = "BrepBodyV2", deny_unknown_fields)]
struct BodyWire {
    #[serde(deserialize_with = "body_schema")]
    schema: BrepSchemaV2,
    id: BodyId,
    #[serde(deserialize_with = "placement")]
    placement: RigidPlacement,
    #[serde(deserialize_with = "shells")]
    shells: Vec<Shell>,
    #[serde(deserialize_with = "faces")]
    faces: Vec<Face>,
    #[serde(deserialize_with = "loops")]
    loops: Vec<Loop>,
    #[serde(deserialize_with = "coedges")]
    coedges: Vec<Coedge>,
    #[serde(deserialize_with = "edges")]
    edges: Vec<Edge>,
    #[serde(deserialize_with = "vertices")]
    vertices: Vec<Vertex>,
}

readers!(
    pub(in crate::brep::v2) point:PointWire=>Vec3,
    frame:FrameWire=>Plane,
    control_point:ControlWire=>ControlPoint,
    nurbs_curve:NurbsCurveWire=>NurbsCurve,
    nurbs_surface:NurbsSurfaceWire=>NurbsSurface,
    pub(in crate::brep::v2) parameter_range:RangeWire=>ParameterRange,
    surface_domain:SurfaceDomainWire=>SurfaceDomain,
    pub(in crate::brep::v2) curve3:Curve3DWire=>Curve3D,
    surface3:Surface3DWire=>Surface3D,
    weighted_uv:WeightedUvWire=>WeightedUv,
    pcurve2:PCurve2DWire=>PCurve2D,
    shell:ShellWire=>Shell,
    face:FaceWire=>Face,
    loop_record:LoopWire=>Loop,
    coedge:CoedgeWire=>Coedge,
    edge:EdgeWire=>Edge,
    vertex:VertexWire=>Vertex,
    pub(in crate::brep::v2) body_record:BodyWire=>BrepBodyV2
);

#[derive(Deserialize)]
#[serde(transparent)]
struct Root(#[serde(deserialize_with = "body_record")] BrepBodyV2);

pub(super) fn decode_stream_v2_json(input: &str) -> Result<BrepBodyV2, BrepV2Error> {
    serde_json::from_str::<Root>(input)
        .map(|x| x.0)
        .map_err(Into::into)
}

#[derive(Deserialize)]
#[serde(remote = "super::MigratedV1", deny_unknown_fields)]
struct MigratedV1Wire {
    #[serde(deserialize_with = "body_record")]
    body: BrepBodyV2,
    top_face_id: FaceId,
}

readers!(migrated_v1_record:MigratedV1Wire=>super::MigratedV1);

#[derive(Deserialize)]
#[serde(transparent)]
struct V1Envelope(#[serde(deserialize_with = "migrated_v1_record")] super::MigratedV1);

pub(super) fn decode_stream_migrated_v1_json(
    input: &str,
) -> Result<super::MigratedV1, BrepV2Error> {
    serde_json::from_str::<V1Envelope>(input)
        .map(|x| x.0)
        .map_err(Into::into)
}

#[cfg(test)]
#[path = "strict_stream_v2_tests.rs"]
mod tests;
