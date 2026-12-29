//! Author independent native geometry and its graph bindings atomically.
//! These descriptors refer only to the existing canonical Rust constructors.
use super::*;
use crate::brep::v2::{
    sweep_extrude::{
        create_extrude_profile, create_loft, create_planar_srf, PlanarProfile, ProfileSegment,
    },
    BrepBodyV2,
};
use crate::{ControlPoint, NurbsCurve};
use serde::de::{Error, SeqAccess};

const MAX_OBJECTS: usize = MAX_AUTHORED_MODEL_ROOTS;
const MAX_SEGMENTS: usize = 256;
const MAX_HOLES: usize = 32;
const MAX_SECTIONS: usize = 8;
const MAX_LOFT_POINTS: usize = 65_536;
const MAX_LOFT_DEGREE: usize = 32;

fn bounded<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    struct List<T, const N: usize>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const N: usize> Visitor<'de> for List<T, N> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "an array of at most {N} items")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> std::result::Result<Vec<T>, A::Error> {
            if a.size_hint().is_some_and(|n| n > N) {
                return Err(A::Error::custom(
                    "authored creation input exceeds its item budget",
                ));
            }
            let mut out = Vec::with_capacity(a.size_hint().unwrap_or(0).min(1024));
            while let Some(item) = a.next_element()? {
                if out.len() == N {
                    return Err(A::Error::custom(
                        "authored creation input exceeds its item budget",
                    ));
                }
                out.push(item);
            }
            Ok(out)
        }
    }
    d.deserialize_seq(List::<T, N>(PhantomData))
}
macro_rules! readers {
    ($($name:ident : $ty:ty, $n:expr),* $(,)?) => {$(
        pub(super) fn $name<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Vec<$ty>, D::Error> {
            bounded::<D, $ty, {$n}>(d)
        }
    )* };
}
readers!(curve_knots: f64, 65_536 + 33, curve_controls: [f64;4], 65_536,
    segments: ProfileSegment, MAX_SEGMENTS, loft_knots: f64, MAX_LOFT_POINTS + MAX_LOFT_DEGREE + 1,
    loft_controls: [f64;4], MAX_LOFT_POINTS);
#[derive(Deserialize)]
#[serde(transparent)]
struct Ring(#[serde(deserialize_with = "segments")] Vec<ProfileSegment>);
fn holes<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<Vec<ProfileSegment>>, D::Error> {
    Ok(bounded::<D, Ring, MAX_HOLES>(d)?
        .into_iter()
        .map(|r| r.0)
        .collect())
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoredProfileV2 {
    #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
    pub frame: RigidPlacement,
    #[serde(deserialize_with = "segments")]
    pub outer: Vec<ProfileSegment>,
    #[serde(deserialize_with = "holes")]
    pub holes: Vec<Vec<ProfileSegment>>,
}
pub(in crate::brep::v2) fn named_profile<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<AuthoredProfileV2, D::Error> {
    Named::<AuthoredProfileV2>::deserialize(d).map(|n| n.0)
}
impl AuthoredProfileV2 {
    fn into_profile(self) -> Result<PlanarProfile> {
        if self.outer.is_empty()
            || self.holes.len() > MAX_HOLES
            || self.holes.iter().any(Vec::is_empty)
            || self.outer.len().saturating_add(
                self.holes
                    .iter()
                    .fold(0usize, |n, r| n.saturating_add(r.len())),
            ) > MAX_SEGMENTS
        {
            return Err(
                invalid("authored profile needs nonempty rings within its segment limit").into(),
            );
        }
        Ok(PlanarProfile {
            frame: self.frame.frame(),
            outer: self.outer,
            holes: self.holes,
        })
    }
    pub(super) fn planar_srf(self, id: BodyId) -> Result<BrepBodyV2> {
        Ok(create_planar_srf(
            id,
            &self.into_profile()?,
            GEOMETRY_TOLERANCE,
        )?)
    }
    pub(super) fn extrude_options(
        self,
        id: BodyId,
        direction: Vec3,
        distance: f64,
        both_sides: bool,
    ) -> Result<BrepBodyV2> {
        Ok(crate::brep::v2::extrude_options::extrude_direction(
            id,
            &self.into_profile()?,
            direction,
            distance,
            both_sides,
            GEOMETRY_TOLERANCE,
        )?)
    }
    pub(super) fn extrude(self, id: BodyId, displacement: Vec3) -> Result<BrepBodyV2> {
        Ok(create_extrude_profile(
            id,
            &self.into_profile()?,
            displacement,
            GEOMETRY_TOLERANCE,
        )?)
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoredLoftSectionV2 {
    pub degree: usize,
    #[serde(deserialize_with = "loft_knots")]
    pub knots: Vec<f64>,
    #[serde(deserialize_with = "loft_controls")]
    pub controls: Vec<[f64; 4]>,
}
pub(in crate::brep::v2) fn loft_sections<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<AuthoredLoftSectionV2>, D::Error> {
    Ok(bounded::<D, Named<AuthoredLoftSectionV2>, MAX_SECTIONS>(d)?
        .into_iter()
        .map(|n| n.0)
        .collect())
}
pub(super) fn create_authored_loft(
    id: BodyId,
    sections: Vec<AuthoredLoftSectionV2>,
) -> Result<BrepBodyV2> {
    if !(2..=MAX_SECTIONS).contains(&sections.len()) {
        return Err(invalid("Loft requires 2–8 open sections").into());
    }
    if sections
        .iter()
        .fold(0usize, |n, s| n.saturating_add(s.controls.len()))
        > super::super::super::session_batch_types::MAX_BATCH_WORK
    {
        return Err(invalid("Loft exceeds its control point budget").into());
    }
    let mut curves = Vec::with_capacity(sections.len());
    for s in sections {
        if !(1..=MAX_LOFT_DEGREE).contains(&s.degree)
            || !(2..=MAX_LOFT_POINTS).contains(&s.controls.len())
            || s.knots.len() != s.controls.len() + s.degree + 1
        {
            return Err(invalid("Loft section has invalid degree, controls or knots").into());
        }
        let controls = s
            .controls
            .into_iter()
            .map(|[x, y, z, w]| ControlPoint::new(Vec3::new(x, y, z), w))
            .collect();
        curves
            .push(NurbsCurve::new(s.degree, s.knots, controls, false).map_err(BrepV2Error::from)?);
    }
    Ok(create_loft(id, &curves, 1e-8)?)
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoredLayerObjectV2 {
    pub object_id: DocumentIdV2,
    pub geometry: AuthoredPrimitiveV2,
}
pub(super) fn objects<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<AuthoredLayerObjectV2>, D::Error> {
    Ok(bounded::<D, Named<AuthoredLayerObjectV2>, MAX_OBJECTS>(d)?
        .into_iter()
        .map(|n| n.0)
        .collect())
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct AuthoredLayerCreateBatchV2 {
    pub layer: DocumentIdV2,
    #[serde(deserialize_with = "objects")]
    pub objects: Vec<AuthoredLayerObjectV2>,
}
impl Serialize for AuthoredLayerCreateBatchV2 {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, s)
    }
}
impl<'de> Deserialize<'de> for AuthoredLayerCreateBatchV2 {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Map;
        impl<'de> Visitor<'de> for Map {
            type Value = AuthoredLayerCreateBatchV2;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a named authored layer batch")
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                a: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                AuthoredLayerCreateBatchV2::deserialize(MapAccessDeserializer::new(a))
            }
        }
        d.deserialize_map(Map)
    }
}
fn work(geometry: &AuthoredPrimitiveV2) -> usize {
    match geometry {
        AuthoredPrimitiveV2::Polyline { points, .. } => points.len(),
        AuthoredPrimitiveV2::NurbsCurve { controls, .. } => controls.len(),
        AuthoredPrimitiveV2::PlanarSrf { profile, .. }
        | AuthoredPrimitiveV2::ExtrudeProfile { profile, .. }
        | AuthoredPrimitiveV2::ExtrudeProfileOptions { profile, .. } => profile
            .holes
            .iter()
            .fold(profile.outer.len(), |n, r| n.saturating_add(r.len())),
        AuthoredPrimitiveV2::LoftSections { sections, .. } => sections
            .iter()
            .fold(0usize, |n, s| n.saturating_add(s.controls.len())),
        _ => 1,
    }
}
pub(super) fn prepare_layer_creations(
    session: &KernelSessionV2,
    graph: &mut DocumentGraphV2,
    layer: DocumentIdV2,
    objects: Vec<AuthoredLayerObjectV2>,
) -> Result<Vec<RecordDelta>> {
    if objects.is_empty()
        || objects.len() > MAX_OBJECTS
        || objects
            .iter()
            .fold(0usize, |n, o| n.saturating_add(work(&o.geometry)))
            > super::super::super::session_batch_types::MAX_BATCH_WORK
    {
        return Err(
            invalid("authored creation batch is empty or exceeds its geometry budget").into(),
        );
    }
    let state = layers::effective_layer_state(graph, &layer)?;
    if !state.visible || state.locked {
        return Err(invalid("cannot create geometry on a hidden or locked layer").into());
    }
    let mut records = Vec::with_capacity(objects.len());
    let mut ids = BTreeSet::new();
    let mut uuids = graph_ids(graph);
    for AuthoredLayerObjectV2 {
        object_id,
        geometry,
    } in objects
    {
        if !good_uuid(&object_id)
            || !uuids.insert(object_id.clone())
            || session.allocated_document.contains(&object_id)
        {
            return Err(invalid("new authored object requires a fresh canonical UUID").into());
        }
        let staged = geometry
            .prepare(session)?
            .ok_or_else(|| invalid("primitive did not prepare geometry"))?;
        if staged.records.len() != 1
            || staged.document.is_some()
            || staged.document_mutation
            || staged.document_batch
            || staged.authored_evolution.is_some()
            || staged.mixed_witness.is_some()
        {
            return Err(invalid("primitive must prepare exactly one new geometry record").into());
        }
        let record = &staged.records[0];
        if record.before.is_some()
            || record.after.as_deref().map(KernelEntityV2::id) != Some(record.id.clone())
            || !ids.insert(record.id.clone())
        {
            return Err(invalid("primitive must insert one distinct new entity").into());
        }
        graph.objects.push(DocumentObjectV2 {
            id: object_id,
            name: String::new(),
            owner: DocumentOwnerV2::Model,
            mode: DocumentObjectModeV2::Normal,
            layer: layer.clone(),
            material: None,
            material_source: DocumentMaterialSourceV2::Layer,
            geometry: DocumentGeometryV2::SessionEntity {
                id: record.id.clone(),
            },
        });
        records.extend(staged.records);
    }
    Ok(records)
}
