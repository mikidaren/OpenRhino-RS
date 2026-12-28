//! Bounded whole-millimetre certificate for the existing planar cutter.
//! Binary64 metres are the persisted/display representation. The in-plane
//! certificate instead runs on recovered integer millimetres: every stored
//! length must be exactly the canonical encoding of one such integer, and
//! every result must still lie on that same grid. Never snap off-grid input.
use super::*;

const GRID: f64 = 1000.;
const MAX_MM: u64 = 1 << 26;
const OP_MM: &str = "planar_wall_opening_mm";

fn outside_grid() -> BrepV2Error {
    unsupported(
        OP_MM,
        "length is not a canonical whole millimetre within the local 2^26 mm bound",
    )
}
fn unsupported_chart() -> BrepV2Error {
    unsupported(
        OP_MM,
        "requires signed-cardinal planar supports and linear boundary charts",
    )
}

fn to_mm(metres: f64) -> R<f64> {
    let n = (metres * GRID).round();
    // A unique exact preimage, not a distance-based rounding policy: the
    // bound leaves > 2^26 binary64 steps between adjacent millimetres.
    if n.is_finite() && n.abs() <= MAX_MM as f64 && (n / GRID).to_bits() == metres.to_bits() {
        Ok(n)
    } else {
        Err(outside_grid())
    }
}

fn to_metres(mm: f64) -> R<f64> {
    let metres = mm / GRID;
    if to_mm(metres)?.to_bits() == mm.to_bits() {
        Ok(metres)
    } else {
        Err(outside_grid())
    }
}

fn exact_offset([u, v]: [i64; 2]) -> R<Uv> {
    if u.unsigned_abs() <= MAX_MM && v.unsigned_abs() <= MAX_MM {
        Ok([u as f64, v as f64])
    } else {
        Err(outside_grid())
    }
}

fn recode_lengths(body: &mut BrepBodyV2, encode: fn(f64) -> R<f64>) -> R<()> {
    let xyz = |p: Vec3| -> R<Vec3> { Ok(Vec3::new(encode(p.x)?, encode(p.y)?, encode(p.z)?)) };
    let uv = |[u, v]: Uv| -> R<Uv> { Ok([encode(u)?, encode(v)?]) };
    let range = |r: &mut ParameterRange| -> R<()> {
        r.min = encode(r.min)?;
        r.max = encode(r.max)?;
        Ok(())
    };
    for vertex in &mut body.vertices {
        vertex.position = xyz(vertex.position)?;
    }
    for edge in &mut body.edges {
        let Curve3D::Line { start, end } = &mut edge.curve else {
            return Err(unsupported_chart());
        };
        *start = xyz(*start)?;
        *end = xyz(*end)?;
    }
    for coedge in &mut body.coedges {
        let PCurve2D::Line { start, end, .. } = &mut coedge.pcurve else {
            return Err(unsupported_chart());
        };
        *start = uv(*start)?;
        *end = uv(*end)?;
    }
    for face in &mut body.faces {
        let Surface3D::Plane { frame } = &mut face.surface else {
            return Err(unsupported_chart());
        };
        for axis in [frame.x_axis, frame.y_axis, frame.normal] {
            Axis::new(axis).map_err(|_| unsupported_chart())?;
        }
        frame.origin = xyz(frame.origin)?;
        range(&mut face.domain.u)?;
        range(&mut face.domain.v)?;
    }
    Ok(())
}

fn edit_through_grid(
    body: &BrepBodyV2,
    tolerance: f64,
    edit_mm: impl FnOnce(&BrepBodyV2, f64) -> R<EditedBody>,
) -> R<EditedBody> {
    if body.coedges.len() > 4096 {
        return Err(unsupported(OP_MM, "requires a bounded shell"));
    }
    validate::validate(body, tolerance)?;
    let mut stock = body.clone();
    stock.placement = RigidPlacement::try_from(Plane::xy())?;
    recode_lengths(&mut stock, to_mm)?;
    let mut edited = edit_mm(&stock, tolerance * GRID)?;
    recode_lengths(&mut edited.body, to_metres)?;
    edited.body.placement = body.placement;
    validate::validate(&edited.body, tolerance)?;
    Ok(edited)
}

/// Cut a straight portal with whole-millimetre UV input on a certified grid.
pub fn cut_planar_wall_opening_mm(
    body: &BrepBodyV2,
    entry: &FaceId,
    exit: &FaceId,
    profile_mm: &[[i64; 2]],
    new_outer_rim: LoopId,
    tolerance: f64,
) -> R<EditedBody> {
    if !(3..=32).contains(&profile_mm.len()) {
        return Err(parameter(
            "profile_mm",
            "expected 3 to 32 whole-millimetre profile points",
        ));
    }
    let profile = profile_mm
        .iter()
        .copied()
        .map(exact_offset)
        .collect::<R<Vec<_>>>()?;
    edit_through_grid(body, tolerance, |stock, t| {
        cut_planar_wall_opening(stock, entry, exit, &profile, new_outer_rim, t)
    })
}

/// One explicitly identified convex aperture on the batch's shared face pair.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct PlanarWallOpeningMmV2 {
    #[serde(deserialize_with = "read_points")]
    pub profile_mm: Vec<[i64; 2]>,
    pub new_outer_rim: LoopId,
}

impl serde::Serialize for PlanarWallOpeningMmV2 {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, s)
    }
}
impl<'de> serde::Deserialize<'de> for PlanarWallOpeningMmV2 {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::{value::MapAccessDeserializer, MapAccess, Visitor};
        struct Named;
        impl<'de> Visitor<'de> for Named {
            type Value = PlanarWallOpeningMmV2;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a named wall opening")
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                PlanarWallOpeningMmV2::deserialize(MapAccessDeserializer::new(map))
            }
        }
        d.deserialize_map(Named)
    }
}

fn read_list<'de, D: serde::Deserializer<'de>, T: serde::Deserialize<'de>, const N: usize>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    use serde::de::{Error, IgnoredAny, SeqAccess, Visitor};
    struct Bounded<T, const N: usize>(std::marker::PhantomData<T>);
    impl<'de, T: serde::Deserialize<'de>, const N: usize> Visitor<'de> for Bounded<T, N> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "an array of at most {N} items")
        }
        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while out.len() < N {
                match seq.next_element()? {
                    Some(item) => out.push(item),
                    None => return Ok(out),
                }
            }
            if seq.next_element::<IgnoredAny>()?.is_some() {
                return Err(A::Error::custom("wall opening batch limit"));
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Bounded::<T, N>(std::marker::PhantomData))
}
fn read_points<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<[i64; 2]>, D::Error> {
    read_list::<D, _, 32>(d)
}
pub(in crate::brep::v2) fn read_opening_rows<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<PlanarWallOpeningMmV2>, D::Error> {
    read_list::<D, _, MAX_WALL_OPENINGS_MM>(d)
}

/// Cut multiple pairwise separated convex apertures through the same opposed
/// supports in a single canonical millimetre edit. All original body-local
/// topology is retained and all new rim IDs are supplied by the caller.
pub fn cut_planar_wall_openings_mm(
    body: &BrepBodyV2,
    entry: &FaceId,
    exit: &FaceId,
    openings: &[PlanarWallOpeningMmV2],
    tolerance: f64,
) -> R<EditedBody> {
    if openings.is_empty() || openings.len() > MAX_WALL_OPENINGS_MM {
        return Err(parameter(
            "openings",
            "expected one to 32 whole-millimetre apertures",
        ));
    }
    let profiles = openings
        .iter()
        .map(|row| {
            if !(3..=32).contains(&row.profile_mm.len()) {
                return Err(parameter(
                    "profile_mm",
                    "expected 3 to 32 whole-millimetre profile points",
                ));
            }
            let points = row
                .profile_mm
                .iter()
                .copied()
                .map(exact_offset)
                .collect::<R<Vec<_>>>()?;
            Ok((points, &row.new_outer_rim))
        })
        .collect::<R<Vec<_>>>()?;
    let profiles: Vec<_> = profiles
        .iter()
        .map(|(points, rim)| (points.as_slice(), *rim))
        .collect();
    edit_through_grid(body, tolerance, |stock, t| {
        cut_openings_in_chart(stock, entry, exit, &profiles, t)
    })
}

/// Move a certified straight portal by integer millimetres along entry UV.
pub fn move_planar_wall_opening_mm(
    body: &BrepBodyV2,
    entry: &FaceId,
    exit: &FaceId,
    outer_rim: &LoopId,
    displacement_mm: [i64; 2],
    tolerance: f64,
) -> R<EditedBody> {
    let displacement = exact_offset(displacement_mm)?;
    edit_through_grid(body, tolerance, |stock, t| {
        move_planar_wall_opening(stock, entry, exit, outer_rim, displacement, t)
    })
}

/// Exact whole-mm exchange coordinate conversion for the independently
/// certified planar wall STEP profile. Unlike the editing recoder, this
/// includes the placement origin. No metric snapping is permitted.
pub(in crate::brep::v2) fn recode_wall_step_mm(body: &BrepBodyV2, into_mm: bool) -> R<BrepBodyV2> {
    let mut copy = body.clone();
    let recode: fn(f64) -> R<f64> = if into_mm { to_mm } else { to_metres };
    recode_lengths(&mut copy, recode)?;
    let mut frame = copy.placement.frame();
    for axis in [frame.x_axis, frame.y_axis, frame.normal] {
        Axis::new(axis).map_err(|_| unsupported_chart())?;
    }
    frame.origin = Vec3::new(
        recode(frame.origin.x)?,
        recode(frame.origin.y)?,
        recode(frame.origin.z)?,
    );
    copy.placement = RigidPlacement::try_from(frame)?;
    Ok(copy)
}
