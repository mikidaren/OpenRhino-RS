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
    struct Items<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Items<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a sequence of at most 256 curve edit members")
        }
        fn visit_seq<S: SeqAccess<'de>>(
            self,
            mut s: S,
        ) -> std::result::Result<Self::Value, S::Error> {
            if s.size_hint().is_some_and(|n| n > LIMIT) {
                return Err(serde::de::Error::custom("too many curve edit members"));
            }
            let mut out = Vec::with_capacity(s.size_hint().unwrap_or(0));
            while out.len() < LIMIT {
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
    d.deserialize_seq(Items(PhantomData))
}

pub(in crate::brep::v2) fn read_curve_edits<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<KernelCurveEditV2>, D::Error> {
    read_bounded(d)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KernelOffsetCornerV2 {
    Sharp,
    Round,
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
        #[serde(deserialize_with = "read_bounded")]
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

/// Certify a rigid planar chart using signed coordinate permutations so all
/// local/world conversions can be checked with exact binary64 TwoSum.
struct Chart {
    frame: Plane,
    x: (usize, f64),
    y: (usize, f64),
    z: usize,
}

impl Chart {
    fn new(p: KernelLocalPlaneV2) -> Result<Self> {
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

    fn project(&self, p: Vec3) -> Result<[f64; 2]> {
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

    fn lift(&self, p: [f64; 2]) -> Result<Vec3> {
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
        let mut p = Vec::with_capacity(pieces.len() + 1);
        for (i, c) in pieces.into_iter().enumerate() {
            let ExactCurve2D::Primitive(Curve2D::Line { start, end }) = c else {
                return Err(unsupported(
                    "a mixed-component join needs a durable exact polycurve representation",
                ));
            };
            if i == 0 {
                p.push(ControlPoint::new(self.lift(start)?, 1.));
            }
            p.push(ControlPoint::new(self.lift(end)?, 1.));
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
}

struct Staged<'a> {
    session: &'a KernelSessionV2,
    claimed: BTreeSet<EntityIdV2>,
    records: Vec<RecordDelta>,
}

impl Staged<'_> {
    fn source(&self, id: &EntityIdV2) -> Result<&Curve3D> {
        match self.session.entity(id) {
            Some(KernelEntityV2::Curve { curve, .. }) => Ok(curve),
            Some(_) => Err(invalid("source entity is not a standalone curve")),
            None => Err(KernelSessionErrorV2::MissingEntity(id.clone())),
        }
    }
    fn claim(&mut self, id: &EntityIdV2) -> Result<()> {
        if self.claimed.len() >= MAX_IMPORT_BATCH_BODIES {
            return Err(invalid("batch write budget exceeded"));
        }
        if !self.claimed.insert(id.clone()) {
            return Err(KernelSessionErrorV2::DuplicateEntity(id.clone()));
        }
        Ok(())
    }
    fn replace(&mut self, id: EntityIdV2, curve: Curve3D) -> Result<()> {
        self.claim(&id)?;
        checked_import_curve(&curve)?;
        if self.source(&id)? == &curve {
            return Ok(());
        }
        let before = self.session.entities.get(&id).cloned();
        let after = Some(Arc::new(KernelEntityV2::Curve {
            id: id.clone(),
            curve,
        }));
        self.records.push(RecordDelta { id, before, after });
        Ok(())
    }
    fn create(&mut self, id: EntityIdV2, curve: Curve3D) -> Result<()> {
        self.claim(&id)?;
        checked_import_curve(&curve)?;
        if let Some(edit) = self.session.insert(KernelEntityV2::Curve { id, curve })? {
            self.records.extend(edit.records);
        }
        Ok(())
    }
    fn chain(&self, ids: &[EntityIdV2], chart: &Chart) -> Result<Vec<ExactCurve2D>> {
        if !(1..=LIMIT).contains(&ids.len()) {
            return Err(invalid("expected a bounded nonempty curve list"));
        }
        if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
            return Err(invalid("duplicate source in curve list"));
        }
        ids.iter()
            .map(|id| chart.planar(self.source(id)?))
            .collect()
    }
    fn rings(&self, ids: &[EntityIdV2], chart: &Chart) -> Result<Vec<ExactCurve2D>> {
        if let [id] = ids {
            if let Curve3D::NurbsCurve { curve } = self.source(id)? {
                if curve.closed
                    && curve.degree == 1
                    && (4..=LIMIT).contains(&curve.control_points.len())
                    && curve.control_points.iter().all(|p| p.weight == 1.)
                    && curve.control_points.first() == curve.control_points.last()
                    && curve.knots.windows(2).enumerate().all(|(i, k)| {
                        if i == 0 || i + 2 == curve.knots.len() {
                            k[0] == k[1]
                        } else {
                            k[0] < k[1]
                        }
                    })
                {
                    let uv = curve
                        .control_points
                        .iter()
                        .map(|p| chart.project(p.pos))
                        .collect::<Result<Vec<_>>>()?;
                    return Ok(uv
                        .windows(2)
                        .map(|v| {
                            Curve2D::Line {
                                start: v[0],
                                end: v[1],
                            }
                            .into()
                        })
                        .collect());
                }
            }
        }
        self.chain(ids, chart)
    }
    fn corner_lines(
        &self,
        ids: &[EntityIdV2],
        chart: &Chart,
        closed: bool,
    ) -> Result<Vec<Curve2D>> {
        if let [id] = ids {
            if let Curve3D::NurbsCurve { curve } = self.source(id)? {
                // A clamped degree-one polyline only, never a sampled curve.
                if curve.closed != closed
                    || curve.degree != 1
                    || !(3..=LIMIT).contains(&curve.control_points.len())
                    || curve.control_points.iter().any(|p| p.weight != 1.)
                    || (curve.control_points.first() == curve.control_points.last()) != closed
                    || curve.knots.len() != curve.control_points.len() + 2
                    || !curve.knots.windows(2).enumerate().all(|(i, k)| {
                        if i == 0 || i + 2 == curve.knots.len() {
                            k[0] == k[1]
                        } else {
                            k[0] < k[1]
                        }
                    })
                {
                    return Err(unsupported(
                        "fillet corners needs a clamped native line polyline",
                    ));
                }
                let uv = curve
                    .control_points
                    .iter()
                    .map(|p| chart.project(p.pos))
                    .collect::<Result<Vec<_>>>()?;
                return Ok(uv
                    .windows(2)
                    .map(|v| Curve2D::Line {
                        start: v[0],
                        end: v[1],
                    })
                    .collect());
            }
        }
        self.chain(ids, chart)?
            .into_iter()
            .map(|c| match c {
                ExactCurve2D::Primitive(p @ Curve2D::Line { .. }) => Ok(p),
                _ => Err(unsupported("fillet corners needs directed native lines")),
            })
            .collect()
    }

    fn offset_primitives(
        &self,
        ids: &[EntityIdV2],
        chart: &Chart,
        closed: bool,
    ) -> Result<Vec<Curve2D>> {
        if let [id] = ids {
            if matches!(self.source(id)?, Curve3D::NurbsCurve { .. }) {
                return self.corner_lines(ids, chart, closed);
            }
        }
        self.chain(ids, chart)?
            .into_iter()
            .map(|p| match p {
                ExactCurve2D::Primitive(v) => Ok(v),
                _ => Err(unsupported("requires exact primitive curves")),
            })
            .collect()
    }
    fn components(
        &mut self,
        ids: Vec<EntityIdV2>,
        curves: Vec<Curve2D>,
        chart: &Chart,
    ) -> Result<()> {
        if ids.len() != curves.len() || ids.len() > LIMIT {
            return Err(invalid(
                "one explicit fresh ID per exact output component required",
            ));
        }
        for (id, c) in ids.into_iter().zip(curves) {
            self.create(id, chart.spatial(c.into())?)?;
        }
        Ok(())
    }
    fn regions(
        &mut self,
        rows: Vec<crate::brep::v2::curve_2d::CurveRegion2D>,
        ids: Vec<KernelCurveRegionIdsV2>,
        chart: &Chart,
    ) -> Result<()> {
        if rows.len() != ids.len() || ids.len() > LIMIT {
            return Err(invalid("result region ID count mismatch"));
        }
        for (row, id) in rows.into_iter().zip(ids) {
            if row.holes.len() != id.holes.len() {
                return Err(invalid("result hole ID count mismatch"));
            }
            region_area_2d(&row)?;
            let ring =
                |p: Vec<Curve2D>| chart.line_chain(p.into_iter().map(Into::into).collect(), true);
            self.create(id.outer, ring(row.outer)?)?;
            for (h, i) in row.holes.into_iter().zip(id.holes) {
                self.create(i, ring(h)?)?;
            }
        }
        Ok(())
    }
    fn corner(
        &mut self,
        incoming: EntityIdV2,
        outgoing: EntityIdV2,
        connector: EntityIdV2,
        chart: Chart,
        edit: impl FnOnce(
            Curve2D,
            Curve2D,
        )
            -> std::result::Result<crate::brep::v2::curve_2d::CornerEdit2D, BrepV2Error>,
    ) -> Result<()> {
        let (ExactCurve2D::Primitive(a), ExactCurve2D::Primitive(b)) = (
            chart.planar(self.source(&incoming)?)?,
            chart.planar(self.source(&outgoing)?)?,
        ) else {
            return Err(unsupported(
                "corner has uncertified support; expected directed primitive lines",
            ));
        };
        let out = edit(a, b)?;
        self.replace(incoming, chart.spatial(out.incoming.into())?)?;
        self.replace(outgoing, chart.spatial(out.outgoing.into())?)?;
        self.create(connector, chart.spatial(out.connector.into())?)
    }

    fn prepare(&mut self, op: KernelCurveEditV2) -> Result<()> {
        use KernelCurveEditV2::*;
        match op {
            Offset2d {
                curve,
                chart,
                distance,
            } => {
                let chart = Chart::new(chart)?;
                let c = chart.planar(self.source(&curve)?)?;
                self.replace(curve, chart.spatial(c.offset(distance)?)?)
            }
            Trim2d {
                curve,
                chart,
                from,
                to,
            } => {
                let chart = Chart::new(chart)?;
                let c = chart.planar(self.source(&curve)?)?;
                if !from.is_finite() || !to.is_finite() || from >= to {
                    return Err(invalid("trim expects an increasing finite source interval"));
                }
                // Curve2D keeps its range in positively-oriented chart
                // angles, even for a reversed traversal. The command speaks
                // the source frame's authored parameter, not those chart angles.
                let (from, to) = match &c {
                    ExactCurve2D::Primitive(
                        Curve2D::Circle {
                            sense: CurveSense2D::Reversed,
                            ..
                        }
                        | Curve2D::Arc {
                            sense: CurveSense2D::Reversed,
                            ..
                        },
                    ) => Chart::reverse_interval(from, to)?,
                    _ => (from, to),
                };
                self.replace(curve, chart.spatial(c.trim(from, to)?)?)
            }
            Fillet2d {
                incoming,
                outgoing,
                connector,
                chart,
                radius,
            } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, |a, b| {
                fillet_curve_2d(a, b, radius)
            }),
            Chamfer2d {
                incoming,
                outgoing,
                connector,
                chart,
                first_setback,
                second_setback,
            } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, |a, b| {
                chamfer_curve_2d(a, b, first_setback, second_setback)
            }),
            JoinCurves {
                pieces,
                result,
                chart,
                closed,
            } => {
                let chart = Chart::new(chart)?;
                let p = join_exact_curves_2d(&self.chain(&pieces, &chart)?, closed)?;
                let curve = match chart.coalesce_arcs(&p, closed)? {
                    Some(arc) => arc,
                    None => chart.line_chain(p, closed)?,
                };
                self.create(result, curve)
            }
            Fillet2dDirected {
                incoming,
                outgoing,
                connector,
                chart,
                radius,
                extend,
            } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, |a, b| {
                fillet_directed_lines_2d(a, b, radius, extend)
            }),
            Chamfer2dDirected {
                incoming,
                outgoing,
                connector,
                chart,
                first_setback,
                second_setback,
                extend,
            } => self.corner(incoming, outgoing, connector, Chart::new(chart)?, |a, b| {
                chamfer_directed_lines_2d(a, b, first_setback, second_setback, extend)
            }),
            JoinCurvesOriented {
                pieces,
                result,
                chart,
                closed,
                allow_reverse,
                tolerance,
            } => {
                let chart = Chart::new(chart)?;
                let p = join_ordered_exact_2d(
                    &self.chain(&pieces, &chart)?,
                    closed,
                    allow_reverse,
                    tolerance,
                )?;
                let curve = match chart.coalesce_arcs(&p, closed)? {
                    Some(arc) => arc,
                    None => chart.line_chain(p, closed)?,
                };
                self.create(result, curve)
            }
            FilletCorners2d {
                pieces,
                results,
                chart,
                closed,
                radius,
            } => {
                let chart = Chart::new(chart)?;
                let lines = self.corner_lines(&pieces, &chart, closed)?;
                let rounded = fillet_corners_2d(&lines, radius, closed)?;
                if results.len() != rounded.len() {
                    return Err(invalid(
                        "fillet corners requires one explicit new ID per component",
                    ));
                }
                for (id, component) in results.into_iter().zip(rounded) {
                    self.create(id, chart.spatial(component.into())?)?;
                }
                Ok(())
            }
            OffsetChain2d {
                pieces,
                results,
                chart,
                closed,
                distance,
                corner,
                both_sides,
            } => {
                let chart = Chart::new(chart)?;
                let source = self.offset_primitives(&pieces, &chart, closed)?;
                let output = if both_sides {
                    offset_both_sides_2d(&source, closed, distance, corner.into())?
                        .into_iter()
                        .flatten()
                        .collect()
                } else {
                    offset_chain_2d(&source, closed, distance, corner.into())?
                };
                self.components(results, output, &chart)
            }
            OffsetThroughPoint2d {
                pieces,
                results,
                chart,
                closed,
                point,
                corner,
            } => {
                let chart = Chart::new(chart)?;
                let source = self.offset_primitives(&pieces, &chart, closed)?;
                let output = offset_chain_through_point_2d(&source, closed, point, corner.into())?;
                self.components(results, output, &chart)
            }
            SplitByCutters2d {
                curve,
                cutters,
                results,
                chart,
            } => {
                let chart = Chart::new(chart)?;
                if cutters.contains(&curve) {
                    return Err(invalid("source cannot also be cutter"));
                }
                let source = chart.planar(self.source(&curve)?)?;
                let output = split_by_cutters_2d(&source, &self.chain(&cutters, &chart)?)?;
                self.components(
                    results,
                    output.into_iter().flat_map(|p| p.curves).collect(),
                    &chart,
                )
            }
            TrimByCutters2d {
                curve,
                cutters,
                results,
                chart,
                remove_at_chart_parameter,
            } => {
                let chart = Chart::new(chart)?;
                if cutters.contains(&curve) {
                    return Err(invalid("source cannot also be cutter"));
                }
                let source = chart.planar(self.source(&curve)?)?;
                let output = trim_by_cutters_2d(
                    &source,
                    &self.chain(&cutters, &chart)?,
                    remove_at_chart_parameter,
                )?;
                self.components(
                    results,
                    output.into_iter().flat_map(|p| p.curves).collect(),
                    &chart,
                )
            }
            Extend2d {
                curve,
                cutters,
                chart,
                end,
                mode,
                distance,
            } => {
                let chart = Chart::new(chart)?;
                if cutters.contains(&curve) {
                    return Err(invalid("source cannot also be cutter"));
                }
                let source = chart.planar(self.source(&curve)?)?;
                let output = match (distance, cutters.is_empty()) {
                    (Some(d), true) => extend_2d(&source, end.into(), mode.into(), d)?,
                    (None, false) => extend_to_cutters_2d(
                        &source,
                        end.into(),
                        mode.into(),
                        &self.chain(&cutters, &chart)?,
                    )?,
                    _ => {
                        return Err(invalid(
                            "specify either distance or cutters, not both or neither",
                        ))
                    }
                };
                self.replace(curve, chart.spatial(output.into())?)
            }
            RoomRegions2d {
                rings,
                results,
                chart,
            } => {
                let chart = Chart::new(chart)?;
                if rings.is_empty()
                    || rings.len() > LIMIT
                    || rings.iter().collect::<BTreeSet<_>>().len() != rings.len()
                {
                    return Err(invalid("expected unique bounded ring IDs"));
                }
                let input = rings
                    .iter()
                    .map(|id| {
                        self.rings(std::slice::from_ref(id), &chart)?
                            .into_iter()
                            .map(|c| match c {
                                ExactCurve2D::Primitive(v) => Ok(v),
                                _ => Err(unsupported("uncertified room ring support")),
                            })
                            .collect::<Result<Vec<_>>>()
                    })
                    .collect::<Result<Vec<_>>>()?;
                self.regions(room_regions_2d(&input)?, results, &chart)
            }
            CurveBoolean2d {
                left,
                right,
                results,
                chart,
                mode,
            } => {
                let chart = Chart::new(chart)?;
                let mode = match mode {
                    KernelCurveBooleanOpV2::Union => CurveBoolean2D::Union,
                    KernelCurveBooleanOpV2::Difference => CurveBoolean2D::Difference,
                    KernelCurveBooleanOpV2::Intersection => CurveBoolean2D::Intersection,
                };
                let rows = exact_curve_boolean_2d(
                    &self.rings(&left, &chart)?,
                    &self.rings(&right, &chart)?,
                    mode,
                )?;
                if results.len() != rows.len() {
                    return Err(invalid(
                        "result region ID count does not match exact Boolean output",
                    ));
                }
                for (row, ids) in rows.into_iter().zip(results) {
                    if ids.holes.len() != row.holes.len() {
                        return Err(invalid("hole ID count does not match exact Boolean output"));
                    }
                    let ring = |p: Vec<Curve2D>| {
                        chart.line_chain(p.into_iter().map(Into::into).collect(), true)
                    };
                    self.create(ids.outer, ring(row.outer)?)?;
                    for (hole, id) in row.holes.into_iter().zip(ids.holes) {
                        self.create(id, ring(hole)?)?;
                    }
                }
                Ok(())
            }
        }
    }
}

impl KernelSessionV2 {
    /// Read-only room certificate query against the immutable current revision.
    /// Each input ID must identify a distinct standalone closed ring.
    pub fn room_area_certificates(
        &self,
        rings: &[EntityIdV2],
        plane: KernelLocalPlaneV2,
    ) -> Result<Vec<crate::brep::v2::curve_2d::regions::AreaCertificate2D>> {
        if rings.is_empty()
            || rings.len() > LIMIT
            || rings.iter().collect::<BTreeSet<_>>().len() != rings.len()
        {
            return Err(invalid("expected unique bounded ring IDs"));
        }
        let chart = Chart::new(plane)?;
        let reader = Staged {
            session: self,
            claimed: BTreeSet::new(),
            records: Vec::new(),
        };
        let inputs = rings
            .iter()
            .map(|id| {
                reader
                    .rings(std::slice::from_ref(id), &chart)?
                    .into_iter()
                    .map(|c| match c {
                        ExactCurve2D::Primitive(v) => Ok(v),
                        _ => Err(unsupported("uncertified room ring support")),
                    })
                    .collect::<Result<Vec<_>>>()
            })
            .collect::<Result<Vec<_>>>()?;
        room_regions_2d(&inputs)?
            .iter()
            .map(|r| region_area_2d(r).map_err(Into::into))
            .collect()
    }

    pub(super) fn prepare_curve_edits(
        &self,
        edits: Vec<KernelCurveEditV2>,
    ) -> Result<Option<EntityEdit>> {
        if !(1..=LIMIT).contains(&edits.len()) {
            return Err(invalid("expected 1 to 256 edits"));
        }
        let mut stage = Staged {
            session: self,
            claimed: BTreeSet::new(),
            records: Vec::new(),
        };
        for edit in edits {
            stage.prepare(edit)?;
        }
        Ok((!stage.records.is_empty()).then_some(EntityEdit {
            records: stage.records,
            authored_evolution: None,
            document: None,
        }))
    }
}

#[cfg(test)]
#[path = "session_curve_edit_tests.rs"]
mod tests;
