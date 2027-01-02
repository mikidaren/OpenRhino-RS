//! Explicit identities and world-space parameters for atomic mixed batches.
//! Existing body-local single-command contracts remain unchanged.
use super::*;
use crate::brep::v2::{command::KernelTransformAxisV2, session_document::DocumentIdV2};
use serde::{Deserialize, Serialize};
use tomo_geom::Plane;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct KernelPointV2 {
    pub id: EntityIdV2,
    #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
    pub point: Vec3,
}
impl Serialize for KernelPointV2 {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        KernelPointV2::serialize(self, s)
    }
}
impl<'de> Deserialize<'de> for KernelPointV2 {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::{value::MapAccessDeserializer, MapAccess, Visitor};
        struct Row;
        impl<'de> Visitor<'de> for Row {
            type Value = KernelPointV2;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a named point entity ID and position")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                a: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                KernelPointV2::deserialize(MapAccessDeserializer::new(a))
            }
        }
        d.deserialize_map(Row)
    }
}
pub(in crate::brep::v2) fn read_batch_points<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<KernelPointV2>, D::Error> {
    read_limited::<D, _, MAX_BATCH_OUTPUTS>(d)
}

// Keep the established topology/subobject and extraction-work envelope.
// Root commands instead stage one native edit within the existing actual
// document/atomic entity import capacity.
pub const MAX_BATCH_TARGETS: usize = 256;
pub const MAX_ROOT_BATCH_TARGETS: usize = super::MAX_IMPORT_BATCH_BODIES;
pub const MAX_ROOT_COPY_OUTPUTS: usize = super::MAX_IMPORT_BATCH_BODIES;
pub const MAX_BATCH_OUTPUTS: usize = 4096;
pub const MAX_BATCH_WORK: usize = 262_144;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BatchTargetV2 {
    Entity { id: EntityIdV2 },
    Instance { id: DocumentIdV2 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchAlignAnchorV2 {
    Min,
    Max,
    Center,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BatchTransformV2 {
    Move {
        world_displacement: Vec3,
    },
    Rotate {
        world_pivot: Vec3,
        world_axis: Vec3,
        quarter_turns: i32,
    },
    RotateAngle {
        world_pivot: Vec3,
        world_axis: Vec3,
        radians: f64,
    },
    Scale {
        world_pivot: Vec3,
        factors: Vec3,
    },
    ScaleAxis {
        world_pivot: Vec3,
        world_axis: Vec3,
        factor: f64,
    },
    ScalePlane {
        world_pivot: Vec3,
        world_normal: Vec3,
        factor: f64,
    },
    ScaleReference {
        world_pivot: Vec3,
        axes: [bool; 3],
        reference_length: f64,
        target_length: f64,
    },
    Mirror {
        world_axis: KernelTransformAxisV2,
        world_coordinate: f64,
    },
    MirrorPlane {
        world_origin: Vec3,
        world_normal: Vec3,
    },
    Orient2Pt {
        source: [Vec3; 2],
        target: [Vec3; 2],
        normal: Vec3,
    },
    Orient3Pt {
        source: [Vec3; 3],
        target: [Vec3; 3],
    },
    Align {
        world_axis: KernelTransformAxisV2,
        anchor: BatchAlignAnchorV2,
        world_coordinate: f64,
    },
    /// Align a native anchor to the plane through world_reference normal to
    /// world_direction. The axis need not be unit or cardinal.
    AlignAlong {
        world_direction: Vec3, world_reference: Vec3, anchor: BatchAlignAnchorV2,
    },
    SetPt {
        axes: [bool; 3],
        world_point: Vec3,
    },
    /// Match checked coordinates in a construction-plane frame. The picked
    /// reference stays in world metres, like all other batch transform picks.
    SetPtInFrame {
        axes: [bool; 3],
        world_point: Vec3,
        frame: Plane,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BatchDestinationV2 {
    Entity {
        entity_id: EntityIdV2,
        object_id: Option<DocumentIdV2>,
    },
    Instance {
        instance_id: DocumentIdV2,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchCopyV2 {
    pub source: BatchTargetV2,
    pub destination: BatchDestinationV2,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BatchArrayPatternV2 {
    Linear {
        world_step: Vec3,
        copies: u32,
    },
    /// Each displacement is measured from the original source selection,
    /// not from the previous copy. The source station itself is excluded.
    Translations {
        #[serde(deserialize_with = "read_translation_stations")]
        world_displacements: Vec<Vec3>,
    },
    Polar {
        world_pivot: Vec3,
        world_axis: Vec3,
        quarter_turn_step: i32,
        copies: u32,
    },
    /// Rigidly rotate all selected sources together. Copies exclude the
    /// original station; every copy is measured directly from the source.
    PolarAngle {
        world_pivot: Vec3,
        world_axis: Vec3,
        radians_step: f64,
        copies: u32,
    },
    Rectangular {
        counts: [u32; 3],
        world_steps: [Vec3; 3],
    },
    Curve {
        rail: EntityIdV2,
        copies: u32,
    },
}

fn read_limited<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>, const LIMIT: usize>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    struct Limited<T, const LIMIT: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const LIMIT: usize> serde::de::Visitor<'de> for Limited<T, LIMIT> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "array with at most {LIMIT} batch rows")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut a: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut rows = Vec::new();
            while rows.len() < LIMIT {
                match a.next_element()? {
                    Some(row) => rows.push(row),
                    None => return Ok(rows),
                }
            }
            if a.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::custom("batch row budget"));
            }
            Ok(rows)
        }
    }
    d.deserialize_seq(Limited::<T, LIMIT>(std::marker::PhantomData))
}
fn read_translation_stations<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<Vec3>, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Station(
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        Vec3,
    );
    let rows = read_limited::<D, Station, MAX_ROOT_COPY_OUTPUTS>(d)?;
    if rows.is_empty() {
        return Err(serde::de::Error::custom("translation station list must be nonempty"));
    }
    Ok(rows.into_iter().map(|row| row.0).collect())
}

pub(in crate::brep::v2) fn read_batch_targets<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<BatchTargetV2>, D::Error> {
    read_limited::<D, _, MAX_ROOT_BATCH_TARGETS>(d)
}
pub(in crate::brep::v2) fn read_batch_copies<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<BatchCopyV2>, D::Error> {
    read_limited::<D, _, MAX_ROOT_COPY_OUTPUTS>(d)
}
pub(in crate::brep::v2) fn read_batch_outputs<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<BatchDestinationV2>, D::Error> {
    // The variant-specific native admission enforces the lower generic
    // array budget; staged translations use the supported root row envelope.
    read_limited::<D, _, MAX_ROOT_COPY_OUTPUTS>(d)
}

/// Actual model-root source identities, with explicit face scope distinct
/// from a whole planar sheet. No display indices are accepted.
#[derive(Debug,Clone,PartialEq,Eq,PartialOrd,Ord,Serialize,Deserialize)]
#[serde(tag="kind",rename_all="snake_case",deny_unknown_fields)]
pub enum ExtrudeSourceV2 {
    Curve { id:EntityIdV2 },
    Sheet { body:BodyId },
    Face { body:BodyId, face:super::super::FaceId },
}
impl ExtrudeSourceV2 {
    pub(super) fn entity_id(&self)->EntityIdV2{
        match self { Self::Curve{id}=>id.clone(), Self::Sheet{body}|Self::Face{body,..}=>EntityIdV2::from(body) }
    }
}
#[derive(Debug,Clone,PartialEq,Eq,Serialize,Deserialize)]
#[serde(remote="Self",deny_unknown_fields)]
pub struct ExtrudeSourceOutputV2 {
    pub source:ExtrudeSourceV2,
    pub entity_id:EntityIdV2,
    #[serde(deserialize_with="required_optional")]
    pub object_id:Option<DocumentIdV2>,
}
pub(in crate::brep::v2) fn required_optional<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>>(d:D)->std::result::Result<Option<T>,D::Error>{Option::deserialize(d)}
impl Serialize for ExtrudeSourceOutputV2 {
    fn serialize<S:serde::Serializer>(&self,s:S)->std::result::Result<S::Ok,S::Error>{ExtrudeSourceOutputV2::serialize(self,s)}
}
impl<'de> Deserialize<'de> for ExtrudeSourceOutputV2 {
    fn deserialize<D:serde::Deserializer<'de>>(d:D)->std::result::Result<Self,D::Error>{
        use serde::de::{value::MapAccessDeserializer,MapAccess,Visitor};
        struct Row;
        impl<'de> Visitor<'de> for Row {
            type Value=ExtrudeSourceOutputV2;
            fn expecting(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.write_str("a named extrusion source and output identity")}
            fn visit_map<M:MapAccess<'de>>(self,m:M)->std::result::Result<Self::Value,M::Error>{ExtrudeSourceOutputV2::deserialize(MapAccessDeserializer::new(m))}
        }
        d.deserialize_map(Row)
    }
}
pub(in crate::brep::v2) fn read_extrude_sources<'de,D:serde::Deserializer<'de>>(d:D)->std::result::Result<Vec<ExtrudeSourceOutputV2>,D::Error>{read_limited::<D,_,MAX_BATCH_TARGETS>(d)}
