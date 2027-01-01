//! Commit exact planar curve edits against the immutable start-of-command scene.
//! No fitted or sampled curve enters the durable entity table.
use super::*;
use crate::brep::v2::{
    command::KernelLocalPlaneV2,
    curve_2d::{
        chamfer_curve_2d,
        corner_join::{
            chamfer_directed_lines_2d, fillet_corners_2d, fillet_directed_lines_2d,
            join_ordered_exact_2d,
        },
        exact_curve_boolean_2d, fillet_curve_2d, join_exact_curves_2d,
        offset_extensions::{
            offset_both_sides_2d, offset_chain_2d, offset_chain_through_point_2d, OffsetCorner2D,
        },
        regions::{region_area_2d, room_regions_2d},
        split_extend::{
            extend_2d, extend_to_cutters_2d, split_by_cutters_2d, trim_by_cutters_2d, ExtendEnd2D,
            ExtendMode2D,
        },
        Curve2D, CurveBoolean2D, CurveSense2D, ExactCurve2D,
    },
    PCurve2D, ParameterRange, WeightedUv,
};
use crate::curve::{ControlPoint, NurbsCurve};
use serde::{
    de::{value::MapAccessDeserializer, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer, Serialize, Serializer,
};
use std::f64::consts::TAU;
use std::{fmt, marker::PhantomData};
use tomo_geom::Plane;

const LIMIT: usize = 256;
// A directed straight chain has exactly one durable pole per source plus
// its final endpoint. The result must fit the standalone NURBS contract.
const MAX_JOIN_LINE_PIECES: usize = crate::brep::v2::session_curve_create::MAX_CONTROLS - 1;
fn join_control_work(edit: &KernelCurveEditV2) -> usize {
    match edit {
        KernelCurveEditV2::JoinCurves { pieces, .. } => pieces.len().saturating_add(1),
        _ => 0,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionDeleteInput {
    #[default]
    No,
    Used,
    All,
}
impl RegionDeleteInput { fn is_no(&self) -> bool { *self == Self::No } }

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelCurveBooleanOpV2 {
    Union,
    Difference,
    Intersection,
}

impl<'de> Deserialize<'de> for KernelCurveBooleanOpV2 {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Mode;
        impl Visitor<'_> for Mode {
            type Value = KernelCurveBooleanOpV2;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a curve Boolean mode string")
            }
            fn visit_str<E: serde::de::Error>(
                self,
                s: &str,
            ) -> std::result::Result<Self::Value, E> {
                use KernelCurveBooleanOpV2::*;
                match s {
                    "union" => Ok(Union),
                    "difference" => Ok(Difference),
                    "intersection" => Ok(Intersection),
                    _ => Err(E::unknown_variant(
                        s,
                        &["union", "difference", "intersection"],
                    )),
                }
            }
        }
        d.deserialize_str(Mode)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KernelCurveRegionIdsV2 {
    pub outer: EntityIdV2,
    pub holes: Vec<EntityIdV2>,
}

impl<'de> Deserialize<'de> for KernelCurveRegionIdsV2 {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            outer: EntityIdV2,
            #[serde(deserialize_with = "read_bounded")]
            holes: Vec<EntityIdV2>,
        }
        struct Named;
        impl<'de> Visitor<'de> for Named {
            type Value = KernelCurveRegionIdsV2;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("named outer and holes curve IDs")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                m: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                let Wire { outer, holes } = Wire::deserialize(MapAccessDeserializer::new(m))?;
                Ok(KernelCurveRegionIdsV2 { outer, holes })
            }
        }
        d.deserialize_map(Named)
    }
}

fn strict_chart<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<KernelLocalPlaneV2, D::Error> {
    let p = crate::brep::v2::migrate::strict_stream_v2::placement(d)?.frame();
    Ok(KernelLocalPlaneV2 {
        origin: p.origin,
        x_axis: p.x_axis,
        y_axis: p.y_axis,
        normal: p.normal,
    })
}

fn read_bounded<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    read_members::<_, _, LIMIT>(d)
}

fn read_join_pieces<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<EntityIdV2>, D::Error> {
    read_members::<_, _, MAX_JOIN_LINE_PIECES>(d)
}

fn read_control_indices<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<usize>, D::Error> {
    // Match the existing standalone NURBS capacity; not the edit-row limit.
    read_members::<_, _, 65_536>(d)
}

fn read_members<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    struct Items<T, const N: usize>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const N: usize> Visitor<'de> for Items<T, N> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "a sequence of at most {N} curve edit members")
        }
        fn visit_seq<S: SeqAccess<'de>>(
            self,
            mut s: S,
        ) -> std::result::Result<Self::Value, S::Error> {
            if s.size_hint().is_some_and(|n| n > N) {
                return Err(serde::de::Error::custom("too many curve edit members"));
            }
            let mut out = Vec::with_capacity(s.size_hint().unwrap_or(0));
            while out.len() < N {
                let Some(item) = s.next_element()? else {
                    return Ok(out);
                };
                out.push(item);
            }
            if s.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::custom("too many curve edit members"));
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Items::<T, N>(PhantomData))
}

#[derive(Deserialize)]
#[serde(transparent)]
struct CurveWorldPick(
    #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")] Vec3,
);

fn read_trim_world_picks<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<Vec3>, D::Error> {
    Ok(read_bounded::<_, CurveWorldPick>(d)?.into_iter().map(|p| p.0).collect())
}

fn read_extend_world_pick<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<Vec3>, D::Error> {
    Ok(Option::<CurveWorldPick>::deserialize(d)?.map(|p| p.0))
}

pub(in crate::brep::v2) fn read_curve_edits<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<KernelCurveEditV2>, D::Error> {
    // Keep the old edit-row limit. The new independently larger directed
    // line chains must also share the actual native batch work allowance.
    struct Edits;
    impl<'de> Visitor<'de> for Edits {
        type Value = Vec<KernelCurveEditV2>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "a sequence of at most {LIMIT} curve edit members")
        }
        fn visit_seq<S: SeqAccess<'de>>(self, mut s: S) -> std::result::Result<Self::Value, S::Error> {
            if s.size_hint().is_some_and(|n| n > LIMIT) {
                return Err(serde::de::Error::custom("too many curve edit members"));
            }
            let mut out = Vec::new();
            let mut join_work = 0usize;
            while out.len() < LIMIT {
                let Some(edit) = s.next_element()? else { return Ok(out); };
                join_work = join_work.saturating_add(join_control_work(&edit));
                if join_work > session_batch_types::MAX_BATCH_WORK {
                    return Err(serde::de::Error::custom("JoinCurves batch control budget exceeded"));
                }
                out.push(edit);
            }
            if s.next_element::<serde::de::IgnoredAny>()?.is_some() {
                return Err(serde::de::Error::custom("too many curve edit members"));
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Edits)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelOffsetCornerV2 {
    Sharp,
    Round,
}
impl Default for KernelOffsetCornerV2 {
    fn default() -> Self { Self::Sharp }
}
impl KernelOffsetCornerV2 {
    fn is_sharp(&self) -> bool { *self == Self::Sharp }
}
impl From<KernelOffsetCornerV2> for OffsetCorner2D {
    fn from(v: KernelOffsetCornerV2) -> Self {
        match v {
            KernelOffsetCornerV2::Sharp => Self::Sharp,
            KernelOffsetCornerV2::Round => Self::Round,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelOffsetCapV2 {
    Flat,
    Round,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelExtendEndV2 {
    Start,
    End,
}
impl From<KernelExtendEndV2> for ExtendEnd2D {
    fn from(v: KernelExtendEndV2) -> Self {
        match v {
            KernelExtendEndV2::Start => Self::Start,
            KernelExtendEndV2::End => Self::End,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelExtendModeV2 {
    Line,
    Arc,
    Smooth,
}
impl From<KernelExtendModeV2> for ExtendMode2D {
    fn from(v: KernelExtendModeV2) -> Self {
        match v {
            KernelExtendModeV2::Line => Self::Line,
            KernelExtendModeV2::Arc => Self::Arc,
            KernelExtendModeV2::Smooth => Self::Smooth,
        }
    }
}

/// Offset/Trim update their source identity. The corner pair replaces each
/// incident line under its existing ID and creates a fresh connector.
/// Join and Boolean leave inputs untouched and consume explicit fresh IDs.
/// Every edit reads the same revision, and duplicate writes fail atomically.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", tag = "operation", deny_unknown_fields)]
pub enum KernelCurveEditV2 {
    /// Move an authored NURBS pole to an absolute world-space location.
    #[serde(rename = "move_curve_control")]
    MoveCurveControl {
        curve: EntityIdV2,
        index: usize,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        point: Vec3,
    },
    /// Set selected coordinates of the same authored poles addressed by
    /// MoveCurveControl. Apply once per curve regardless of pole count.
    #[serde(rename = "set_curve_control_coordinates")]
    SetCurveControlCoordinates {
        curve: EntityIdV2,
        #[serde(deserialize_with = "read_control_indices")]
        indices: Vec<usize>,
        axes: [bool; 3],
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        world_point: Vec3,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        frame: Option<Plane>,
    },
    #[serde(rename = "rebuild_curves")]
    RebuildCurves {
        #[serde(deserialize_with = "read_bounded")]
        sources: Vec<EntityIdV2>,
        count: usize,
        degree: usize,
    },
    #[serde(rename = "offset_2d")]
    Offset2d {
        curve: EntityIdV2,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        distance: f64,
    },
    /// Restrict the parameter interval of the existing entity, including the
    /// authored angular direction of a clockwise source.
    #[serde(rename = "trim_2d")]
    Trim2d {
        curve: EntityIdV2,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        from: f64,
        to: f64,
    },
    #[serde(rename = "fillet_2d")]
    Fillet2d {
        incoming: EntityIdV2,
        outgoing: EntityIdV2,
        connector: EntityIdV2,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        radius: f64,
    },
    #[serde(rename = "chamfer_2d")]
    Chamfer2d {
        incoming: EntityIdV2,
        outgoing: EntityIdV2,
        connector: EntityIdV2,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        first_setback: f64,
        second_setback: f64,
    },
    #[serde(rename = "join_curves")]
    JoinCurves {
        #[serde(deserialize_with = "read_join_pieces")]
        pieces: Vec<EntityIdV2>,
        result: EntityIdV2,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        closed: bool,
    },
    /// Directed perpendicular support intersection; extension must be explicit.
    #[serde(rename = "fillet_2d_directed")]
    Fillet2dDirected {
        incoming: EntityIdV2,
        outgoing: EntityIdV2,
        connector: EntityIdV2,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        radius: f64,
        extend: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        reverse_incoming: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        reverse_outgoing: bool,
        /// Resolve two world-space supports at native modelling precision.
        #[serde(default, skip_serializing_if = "is_false")]
        engineering: bool,
        /// Finite conic trim: world-space retained-side picks in operand order.
        /// These are authoritative instead of the legacy line reversal flags.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        retained_picks: Option<[Vec3; 2]>,
        /// Publish only the connector, leaving both input objects unchanged.
        #[serde(default, skip_serializing_if = "is_false")]
        connector_only: bool,
        /// Join the trimmed operands and connector into one exact curve.
        #[serde(default, skip_serializing_if = "is_false")]
        join: bool,
    },
    #[serde(rename = "chamfer_2d_directed")]
    Chamfer2dDirected {
        incoming: EntityIdV2,
        outgoing: EntityIdV2,
        connector: EntityIdV2,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        first_setback: f64,
        second_setback: f64,
        extend: bool,
        /// World-space retained-side hints in operand order.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        retained_picks: Option<[Vec3; 2]>,
        /// Publish only the connector, leaving both input objects unchanged.
        #[serde(default, skip_serializing_if = "is_false")]
        connector_only: bool,
        /// Join the trimmed operands and connector into one exact curve.
        #[serde(default, skip_serializing_if = "is_false")]
        join: bool,
    },
    /// Preserve originals; optional reversal is exact. Genuine gaps are not snapped.
    #[serde(rename = "join_curves_oriented")]
    JoinCurvesOriented {
        #[serde(deserialize_with = "read_bounded")]
        pieces: Vec<EntityIdV2>,
        result: EntityIdV2,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        closed: bool,
        allow_reverse: bool,
        tolerance: f64,
    },
    /// Keep original lines/polyline; emit independently addressable native components.
    #[serde(rename = "fillet_corners_2d")]
    FilletCorners2d {
        #[serde(deserialize_with = "read_bounded")]
        pieces: Vec<EntityIdV2>,
        #[serde(deserialize_with = "read_bounded")]
        results: Vec<EntityIdV2>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        closed: bool,
        radius: f64,
    },
    /// Emit fresh exact component IDs, preserving source entities. Both sides
    /// orders positive offset components before negative offset components.
    #[serde(rename = "offset_chain_2d")]
    OffsetChain2d {
        #[serde(deserialize_with = "read_bounded")]
        pieces: Vec<EntityIdV2>,
        #[serde(deserialize_with = "read_bounded")]
        results: Vec<EntityIdV2>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        closed: bool,
        distance: f64,
        corner: KernelOffsetCornerV2,
        both_sides: bool,
    },
    #[serde(rename = "offset_through_point_2d")]
    OffsetThroughPoint2d {
        #[serde(deserialize_with = "read_bounded")]
        pieces: Vec<EntityIdV2>,
        #[serde(deserialize_with = "read_bounded")]
        results: Vec<EntityIdV2>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        closed: bool,
        point: [f64; 2],
        corner: KernelOffsetCornerV2,
    },
    /// Create exact split components by fresh IDs, preserving the input.
    #[serde(rename = "split_by_cutters_2d")]
    SplitByCutters2d {
        curve: EntityIdV2,
        #[serde(deserialize_with = "read_bounded")]
        cutters: Vec<EntityIdV2>,
        #[serde(deserialize_with = "read_bounded")]
        results: Vec<EntityIdV2>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
    },
    /// Like split, omit the selected interval from the result. Selection
    /// parameter is in the local chart support, not the clockwise source frame.
    #[serde(rename = "trim_by_cutters_2d")]
    TrimByCutters2d {
        curve: EntityIdV2,
        #[serde(deserialize_with = "read_bounded")]
        cutters: Vec<EntityIdV2>,
        #[serde(deserialize_with = "read_bounded")]
        results: Vec<EntityIdV2>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        remove_at_chart_parameter: f64,
    },
    /// Extend existing curve in-place, either by positive length or to finite cutters.
    #[serde(rename = "extend_2d")]
    Extend2d {
        curve: EntityIdV2,
        #[serde(deserialize_with = "read_bounded")]
        cutters: Vec<EntityIdV2>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        end: KernelExtendEndV2,
        mode: KernelExtendModeV2,
        distance: Option<f64>,
    },
    /// Select the discarded interval from the chart-space cursor; unlike the
    /// legacy cutter query, replace the source and keep only its survivors.
    #[serde(rename = "trim_picked")]
    TrimPicked {
        curve: EntityIdV2,
        #[serde(deserialize_with = "read_bounded")]
        cutters: Vec<EntityIdV2>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        pick: [f64; 2],
        /// Additional clicked intervals of this same original curve, committed
        /// together; each cursor is compared to the immutable cutter split.
        #[serde(default, deserialize_with = "read_bounded", skip_serializing_if = "Vec::is_empty")]
        additional_picks: Vec<[f64; 2]>,
        /// The same ordered hits before projection loses chart-normal depth.
        #[serde(default, deserialize_with = "read_trim_world_picks", skip_serializing_if = "Vec::is_empty")]
        world_picks: Vec<Vec3>,
        output_prefix: EntityIdV2,
    },
    /// Positive distance selects a side; null passes through the picked point.
    #[serde(rename = "offset_picked")]
    OffsetPicked {
        curve: EntityIdV2,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        pick: [f64; 2],
        distance: Option<f64>,
        /// Fixed-distance native line only; left then right of source traversal.
        #[serde(default, skip_serializing_if = "is_false")]
        both_sides: bool,
        #[serde(default, skip_serializing_if = "KernelOffsetCornerV2::is_sharp")]
        corner: KernelOffsetCornerV2,
        /// Join both offset rails as a single closed outline, not a pair receipt.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cap: Option<KernelOffsetCapV2>,
        output_prefix: EntityIdV2,
    },
    #[serde(rename = "extend_picked")]
    ExtendPicked {
        curve: EntityIdV2,
        #[serde(deserialize_with = "read_bounded")]
        cutters: Vec<EntityIdV2>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        pick: [f64; 2],
        /// The actual 3D hit before projection into the cursor chart.
        #[serde(default, deserialize_with = "read_extend_world_pick", skip_serializing_if = "Option::is_none")]
        world_pick: Option<Vec3>,
    },
    /// Classify individually closed curve entities as rooms, holes and islands.
    /// Geometry and area certificates must be valid before any output commits.
    #[serde(rename = "room_regions_2d")]
    RoomRegions2d {
        #[serde(deserialize_with = "read_bounded")]
        rings: Vec<EntityIdV2>,
        #[serde(deserialize_with = "read_bounded")]
        results: Vec<KernelCurveRegionIdsV2>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
    },
    /// Keep picked bounded regions; original inputs are not deleted.
    #[serde(rename = "curve_boolean_regions")]
    CurveBooleanRegions {
        #[serde(deserialize_with = "read_bounded")]
        sources: Vec<EntityIdV2>,
        #[serde(deserialize_with = "replacement::points_wire")]
        picks: Vec<Vec3>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        combine: bool,
        #[serde(default, skip_serializing_if = "RegionDeleteInput::is_no")]
        delete_input: RegionDeleteInput,
        output_prefix: EntityIdV2,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer: Option<crate::brep::v2::session_document::DocumentIdV2>,
    },
    #[serde(rename = "curve_boolean_2d")]
    CurveBoolean2d {
        #[serde(deserialize_with = "read_bounded")]
        left: Vec<EntityIdV2>,
        #[serde(deserialize_with = "read_bounded")]
        right: Vec<EntityIdV2>,
        #[serde(deserialize_with = "read_bounded")]
        results: Vec<KernelCurveRegionIdsV2>,
        #[serde(deserialize_with = "strict_chart")]
        chart: KernelLocalPlaneV2,
        mode: KernelCurveBooleanOpV2,
    },
}

// Old single-side command and checkpoint witnesses retain their serialized form.
fn is_false(flag: &bool) -> bool {
    !*flag
}

// Internally tagged derives can accept positional arrays containing an
// otherwise valid operation. Force the top-level record through map access.
struct NamedEdit<D>(D);
impl<'de, D: Deserializer<'de>> Deserializer<'de> for NamedEdit<D> {
    type Error = D::Error;
    fn deserialize_any<V: Visitor<'de>>(self, v: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_map(v)
    }
    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}
impl<'de> Deserialize<'de> for KernelCurveEditV2 {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        Self::deserialize(NamedEdit(d))
    }
}
impl Serialize for KernelCurveEditV2 {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, s)
    }
}

fn invalid(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::InvalidParameter {
        field: "curve edit",
        reason: reason.into(),
    }
    .into()
}

fn unsupported(reason: &str) -> KernelSessionErrorV2 {
    BrepV2Error::UnsupportedGeometry {
        operation: "committed planar curve edit",
        reason: reason.into(),
    }
    .into()
}

fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

fn exact_sum(a: f64, b: f64) -> Result<f64> {
    let sum = a + b;
    let z = sum - a;
    if sum.is_finite() && (a - (sum - z)) + (b - z) == 0. {
        Ok(sum)
    } else {
        Err(unsupported("chart arithmetic is not exactly representable"))
    }
}

fn cardinal(v: Vec3) -> Option<(usize, f64)> {
    let a = xyz(v);
    (0..3).find_map(|i| {
        (a[i].abs() == 1. && (0..3).all(|j| i == j || a[j] == 0.)).then_some((i, a[i]))
    })
}

/// A rigid local chart for one source, without changing the coordinate or
/// topology predicates used by multi-operand edits.
struct UnaryChart {
    placement: RigidPlacement,
    pick_shift: [f64; 2],
}

fn rigid_plane(input: KernelLocalPlaneV2) -> Result<RigidPlacement> {
    RigidPlacement::try_from(Plane::from(input)).map_err(|_| invalid("expected a finite right-handed orthonormal chart"))
}

impl UnaryChart {
    fn for_line(input: KernelLocalPlaneV2, start: Vec3, end: Vec3) -> Result<Self> {
        let chart = rigid_plane(input)?;
        let mut frame = chart.frame();
        let local = chart.local_point(start).map_err(|_| invalid("unrepresentable line anchor"))?;
        let anchored = Chart::new(input).and_then(|c| {
            c.project(start)?;
            c.project(end)?;
            Ok(())
        }).is_err();
        let pick_shift = if anchored {
            frame.origin = start;
            [local.x, local.y]
        } else { [0., 0.] };
        let placement = RigidPlacement::try_from(frame).map_err(|_| invalid("invalid line frame"))?;
        let delta = end - start;
        if delta.dot(frame.normal).abs() > GEOMETRY_TOLERANCE {
            return Err(unsupported("line direction is outside the work plane"));
        }
        Ok(Self { placement, pick_shift })
    }

    fn project(&self, point: Vec3) -> Result<[f64; 2]> {
        let p = self.placement.local_point(point).map_err(|_| invalid("unrepresentable local line point"))?;
        Ok([p.x, p.y])
    }

    fn pick(&self, point: [f64; 2]) -> [f64; 2] {
        [point[0] - self.pick_shift[0], point[1] - self.pick_shift[1]]
    }

    fn line(&self, start: Vec3, end: Vec3) -> Result<Curve2D> {
        Ok(Curve2D::Line { start: self.project(start)?, end: self.project(end)? })
    }

    fn lift(&self, point: [f64; 2]) -> Result<Vec3> {
        let local = Vec3::new(point[0], point[1], 0.);
        let world = self.placement.world_point(local).map_err(|_| invalid("unrepresentable world line point"))?;
        let roundtrip = self.placement.local_point(world).map_err(|_| invalid("unrepresentable local line point"))?;
        if roundtrip.distance(local) > GEOMETRY_TOLERANCE {
            return Err(unsupported("line edit exceeds model precision at this location"));
        }
        Ok(world)
    }

    fn spatial_line(&self, line: Curve2D) -> Result<Curve3D> {
        let Curve2D::Line { start, end } = line else { unreachable!("unary line solver") };
        Ok(Curve3D::Line { start: self.lift(start)?, end: self.lift(end)? })
    }
}

fn conic_sense(input: KernelLocalPlaneV2, frame: &Plane) -> Result<f64> {
    let normal = rigid_plane(input)?.frame().normal;
    if normal.cross(frame.normal).length() > GEOMETRY_TOLERANCE {
        return Err(unsupported("curve plane is not parallel to the work plane"));
    }
    Ok(normal.dot(frame.normal).signum())
}

fn conic_with_radius(source: &Curve3D, radius: f64) -> Result<Curve3D> {
    let output = match *source {
        Curve3D::Circle { frame, .. } => Curve3D::Circle { frame, radius },
        Curve3D::Arc { frame, angles, .. } => Curve3D::Arc { frame, radius, angles },
        _ => unreachable!("analytic circular source"),
    };
    checked_import_curve(&output)?;
    Ok(output)
}

/// Rectangle Boolean accepts a source-aligned rigid chart. Unlike the exact
/// signed-cardinal chart, this path verifies binary64 world conversions at
/// the model tolerance rather than requiring each rotation to be lossless.
struct RectangleBooleanChart(RigidPlacement);

impl RectangleBooleanChart {
    fn new(input: KernelLocalPlaneV2, first: [Vec3; 4]) -> Result<Self> {
        let requested = rigid_plane(input)?;
        let frame = requested.frame();
        let anchor = requested
            .local_point(first[0])
            .map_err(|_| invalid("unrepresentable rectangle origin"))?;
        if anchor.z.abs() > GEOMETRY_TOLERANCE {
            return Err(unsupported("rectangle is outside the Boolean plane"));
        }
        let edge = first[1] - first[0];
        let x = edge - frame.normal * edge.dot(frame.normal);
        if x.length() <= GEOMETRY_TOLERANCE {
            return Err(unsupported(
                "rectangle side is shorter than the model tolerance",
            ));
        }
        let x = x.normalize();
        let aligned = Plane {
            origin: first[0],
            x_axis: x,
            y_axis: frame.normal.cross(x).normalize(),
            normal: frame.normal,
        };
        RigidPlacement::try_from(aligned)
            .map(Self)
            .map_err(|_| invalid("unrepresentable rectangle frame"))
    }

    fn local(&self, p: Vec3) -> Result<Vec3> {
        self.0
            .local_point(p)
            .map_err(|_| invalid("unrepresentable local rectangle point"))
    }

    fn lift(&self, [x, y]: [f64; 2]) -> Result<Vec3> {
        let p = Vec3::new(x, y, 0.);
        let world = self
            .0
            .world_point(p)
            .map_err(|_| invalid("unrepresentable world rectangle point"))?;
        if self.local(world)?.distance(p) > GEOMETRY_TOLERANCE {
            return Err(unsupported(
                "rectangle edit exceeds model precision at this location",
            ));
        }
        Ok(world)
    }

    fn rectangle(
        &self,
        points: [Vec3; 4],
        match_bounds: Option<[[f64; 2]; 2]>,
    ) -> Result<(Vec<ExactCurve2D>, [[f64; 2]; 2])> {
        let local = [
            self.local(points[0])?,
            self.local(points[1])?,
            self.local(points[2])?,
            self.local(points[3])?,
        ];
        let bounds = |axis: fn(Vec3) -> f64| {
            let values = local.map(axis);
            let lo = values.into_iter().fold(f64::INFINITY, f64::min);
            let hi = values.into_iter().fold(f64::NEG_INFINITY, f64::max);
            [lo, hi]
        };
        let mut xy = [bounds(|p| p.x), bounds(|p| p.y)];
        if let Some(other) = match_bounds {
            for (axis, to_match) in xy.iter_mut().zip(other) {
                let scale = axis
                    .iter()
                    .chain(to_match.iter())
                    .map(|v| v.abs())
                    .fold(1., f64::max);
                // Absorb projection roundoff for a shared support, not
                // sub-tolerance but representable separation between sides.
                let roundoff = (16. * f64::EPSILON * scale).min(GEOMETRY_TOLERANCE * 0.25);
                let snapped = axis.map(|v| {
                    to_match
                        .into_iter()
                        .find(|other| (v - other).abs() <= roundoff)
                        .unwrap_or(v)
                });
                if snapped[0] < snapped[1] {
                    *axis = snapped;
                }
            }
        }
        let nearest = |v: f64, [lo, hi]: [f64; 2]| {
            if (v - lo).abs() <= (v - hi).abs() {
                lo
            } else {
                hi
            }
        };
        let corners = local.map(|p| [nearest(p.x, xy[0]), nearest(p.y, xy[1])]);
        for (point, corner) in points.into_iter().zip(corners) {
            if self.lift(corner)?.distance(point) > GEOMETRY_TOLERANCE {
                return Err(unsupported(
                    "expected coplanar rectangles with parallel corresponding sides",
                ));
            }
        }
        let curves = (0..4)
            .map(|i| {
                Curve2D::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                }
                .into()
            })
            .collect();
        Ok((curves, xy))
    }
}

/// Certify a rigid planar chart using signed coordinate permutations so all
/// local/world conversions can be checked with exact binary64 TwoSum.
pub(super) struct Chart {
    frame: Plane,
    x: (usize, f64),
    y: (usize, f64),
    z: usize,
}

impl Chart {
    pub(super) fn new(p: KernelLocalPlaneV2) -> Result<Self> {
        let frame = Plane::from(p);
        let (Some(x), Some(y), Some((z, _))) = (
            cardinal(frame.x_axis),
            cardinal(frame.y_axis),
            cardinal(frame.normal),
        ) else {
            return Err(unsupported("expected signed cardinal chart axes"));
        };
        if x.0 == y.0
            || frame.x_axis.cross(frame.y_axis) != frame.normal
            || xyz(frame.origin).iter().any(|v| !v.is_finite())
        {
            return Err(invalid("expected a finite right-handed orthogonal chart"));
        }
        Ok(Self { frame, x, y, z })
    }

    pub(super) fn project(&self, p: Vec3) -> Result<[f64; 2]> {
        let (p, q) = (xyz(p), xyz(self.frame.origin));
        if p[self.z] != q[self.z] {
            return Err(unsupported(
                "curve or control point is outside the exact chart plane",
            ));
        }
        Ok([
            self.x.1 * exact_sum(p[self.x.0], -q[self.x.0])?,
            self.y.1 * exact_sum(p[self.y.0], -q[self.y.0])?,
        ])
    }

    pub(super) fn lift(&self, p: [f64; 2]) -> Result<Vec3> {
        let mut q = xyz(self.frame.origin);
        q[self.x.0] = exact_sum(q[self.x.0], self.x.1 * p[0])?;
        q[self.y.0] = exact_sum(q[self.y.0], self.y.1 * p[1])?;
        Ok(Vec3::new(q[0], q[1], q[2]))
    }

    fn circle_frame(&self, center: [f64; 2], sense: CurveSense2D) -> Result<Plane> {
        let sign = if sense == CurveSense2D::Forward {
            1.
        } else {
            -1.
        };
        Ok(Plane {
            origin: self.lift(center)?,
            x_axis: self.frame.x_axis,
            y_axis: self.frame.y_axis * sign,
            normal: self.frame.normal * sign,
        })
    }

    fn sense(&self, frame: &Plane) -> Result<CurveSense2D> {
        if frame.x_axis != self.frame.x_axis {
            return Err(unsupported(
                "arc or circle angular origin does not match the exact chart",
            ));
        }
        if frame.y_axis == self.frame.y_axis && frame.normal == self.frame.normal {
            Ok(CurveSense2D::Forward)
        } else if frame.y_axis == self.frame.y_axis * -1. && frame.normal == self.frame.normal * -1.
        {
            Ok(CurveSense2D::Reversed)
        } else {
            Err(unsupported(
                "arc or circle angular orientation does not match the exact chart",
            ))
        }
    }

    fn reverse_interval(min: f64, max: f64) -> Result<(f64, f64)> {
        // Complement symbolic cardinals in the same vocabulary as the
        // canonical kernel. Subtracting a generic angle from the rounded
        // binary64 turn constant alone does not certify geometric identity.
        let cardinal = [
            0.,
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::PI,
            3. * std::f64::consts::FRAC_PI_2,
            TAU,
        ];
        let complement = |a| {
            if let Some(i) = cardinal.iter().position(|&p| p == a) {
                Ok(cardinal[4 - i])
            } else {
                Err(unsupported(
                    "clockwise arc endpoints need certified cardinal phases",
                ))
            }
        };
        Ok((complement(max)?, complement(min)?))
    }

    fn planar(&self, curve: &Curve3D) -> Result<ExactCurve2D> {
        let primitive = match curve {
            Curve3D::Line { start, end } => Curve2D::Line {
                start: self.project(*start)?,
                end: self.project(*end)?,
            },
            Curve3D::Circle { frame, radius } => Curve2D::Circle {
                center: self.project(frame.origin)?,
                radius: *radius,
                sense: self.sense(frame)?,
            },
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => {
                let sense = self.sense(frame)?;
                let (min, max) = if sense == CurveSense2D::Forward {
                    (angles.min, angles.max)
                } else {
                    Self::reverse_interval(angles.min, angles.max)?
                };
                Curve2D::Arc {
                    center: self.project(frame.origin)?,
                    radius: *radius,
                    min,
                    max,
                    sense,
                }
            }
            Curve3D::NurbsCurve { curve } => {
                if curve.closed {
                    return Err(unsupported(
                        "operation needs an open NURBS chart, not a closed periodic merge",
                    ));
                }
                let (min, max) = curve.domain();
                let pcurve = PCurve2D::NurbsCurve {
                    degree: curve.degree,
                    knots: curve.knots.clone(),
                    control_points: curve
                        .control_points
                        .iter()
                        .map(|p| {
                            Ok(WeightedUv {
                                position: self.project(p.pos)?,
                                weight: p.weight,
                            })
                        })
                        .collect::<Result<_>>()?,
                    domain: ParameterRange { min, max },
                };
                return Ok(ExactCurve2D::try_from(pcurve)?);
            }
            Curve3D::Ellipse { .. } => {
                return Err(unsupported(
                    "ellipse is not in the certified non-sampled planar operation family",
                ))
            }
        };
        Ok(primitive.into())
    }

    fn spatial(&self, c: ExactCurve2D) -> Result<Curve3D> {
        Ok(match c {
            ExactCurve2D::Primitive(Curve2D::Line { start, end }) => Curve3D::Line {
                start: self.lift(start)?,
                end: self.lift(end)?,
            },
            ExactCurve2D::Primitive(Curve2D::Circle {
                center,
                radius,
                sense,
            }) => Curve3D::Circle {
                frame: self.circle_frame(center, sense)?,
                radius,
            },
            ExactCurve2D::Primitive(Curve2D::Arc {
                center,
                radius,
                min,
                max,
                sense,
            }) => {
                let (min, max) = if sense == CurveSense2D::Forward {
                    (min, max)
                } else {
                    Self::reverse_interval(min, max)?
                };
                Curve3D::Arc {
                    frame: self.circle_frame(center, sense)?,
                    radius,
                    angles: ParameterRange { min, max },
                }
            }
            ExactCurve2D::Nurbs(n) => {
                let PCurve2D::NurbsCurve {
                    degree,
                    knots,
                    control_points,
                    ..
                } = n.into_pcurve()
                else {
                    return Err(invalid("expected a certified rational chart"));
                };
                let control_points = control_points
                    .into_iter()
                    .map(|p| Ok(ControlPoint::new(self.lift(p.position)?, p.weight)))
                    .collect::<Result<Vec<_>>>()?;
                Curve3D::NurbsCurve {
                    curve: NurbsCurve::unchecked(degree, knots, control_points, false),
                }
            }
        })
    }

    /// An uninterrupted run on one authored circle is itself a single
    /// analytic arc. Do not infer supports, unwrap seams, or accept overlaps.
    fn coalesce_arcs(&self, pieces: &[ExactCurve2D], closed: bool) -> Result<Option<Curve3D>> {
        let [ExactCurve2D::Primitive(Curve2D::Arc {
            center,
            radius,
            min,
            max,
            sense,
        }), tail @ ..] = pieces
        else {
            return Ok(None);
        };
        if tail.is_empty() {
            return Ok(None);
        }
        let (mut lo, mut hi) = (*min, *max);
        for next in tail {
            let ExactCurve2D::Primitive(Curve2D::Arc {
                center: q,
                radius: r,
                min: a,
                max: b,
                sense: d,
            }) = next
            else {
                return Ok(None);
            };
            if (q, r, d) != (center, radius, sense) {
                return Err(unsupported(
                    "joined arcs require one exact circle, radius and direction",
                ));
            }
            if *sense == CurveSense2D::Forward && *a == hi {
                hi = *b;
            } else if *sense == CurveSense2D::Reversed && *b == lo {
                lo = *a;
            } else {
                return Err(unsupported(
                    "joined arcs require contiguous unwrapped angular bounds",
                ));
            }
        }
        if (lo, hi) == (0., TAU) && closed {
            return Ok(Some(
                self.spatial(
                    Curve2D::Circle {
                        center: *center,
                        radius: *radius,
                        sense: *sense,
                    }
                    .into(),
                )?,
            ));
        }
        if closed || (lo, hi) == (0., TAU) {
            return Err(unsupported(
                "only an explicitly closed, exactly one-turn run can form a circle",
            ));
        }
        Ok(Some(
            self.spatial(
                Curve2D::Arc {
                    center: *center,
                    radius: *radius,
                    min: lo,
                    max: hi,
                    sense: *sense,
                }
                .into(),
            )?,
        ))
    }

    /// Exact degree-1 path through already-certified connected line ends:
    /// integer knots preserve every component without fitting or resampling.
    fn line_chain(&self, pieces: Vec<ExactCurve2D>, closed: bool) -> Result<Curve3D> {
        if let [only] = pieces.as_slice() {
            return self.spatial(only.clone());
        }
        lifted_line_chain(pieces, closed, |p| self.lift(p))
    }
}

fn lifted_line_chain(
    pieces: Vec<ExactCurve2D>,
    closed: bool,
    lift: impl Fn([f64; 2]) -> Result<Vec3>,
) -> Result<Curve3D> {
    let mut p = Vec::with_capacity(pieces.len() + 1);
    for (i, c) in pieces.into_iter().enumerate() {
        let ExactCurve2D::Primitive(Curve2D::Line { start, end }) = c else {
            return Err(unsupported(
                "a mixed-component join needs a durable exact polycurve representation",
            ));
        };
        if i == 0 {
            p.push(ControlPoint::new(lift(start)?, 1.));
        }
        p.push(ControlPoint::new(lift(end)?, 1.));
    }
    let n = p.len() - 1;
    let knots = std::iter::once(0.)
        .chain((0..=n).map(|i| i as f64))
        .chain(std::iter::once(n as f64))
        .collect();
    Ok(Curve3D::NurbsCurve {
        curve: NurbsCurve::unchecked(1, knots, p, closed),
    })
}

#[path = "session_curve_edit_stage.rs"]
mod stage;

#[cfg(test)]
#[path = "session_curve_edit_tests.rs"]
mod tests;

#[path = "session_exact_split_curves.rs"]
pub(super) mod replacement;
