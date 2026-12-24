//! Read-only geometric query over the registered committed document. A result
//! does not establish a native pointer event, visible pane or selection token.
use serde::{
    de::{self, value::MapAccessDeserializer, MapAccess, Visitor},
    Deserialize, Deserializer,
};
use serde_json::{json, Value};
use std::fmt;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    projection::ProjectionView,
    projection_hlr::face_hit::{query_cardinal_face_hit, FaceQueryDisplay, FaceQueryResult},
    session::KernelSessionV2,
};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum CardinalView {
    Front,
    Back,
    Top,
    Bottom,
    Right,
    Left,
}
impl From<CardinalView> for ProjectionView {
    fn from(v: CardinalView) -> Self {
        match v {
            CardinalView::Front => Self::Front,
            CardinalView::Back => Self::Back,
            CardinalView::Top => Self::Top,
            CardinalView::Bottom => Self::Bottom,
            CardinalView::Right => Self::Right,
            CardinalView::Left => Self::Left,
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Display {
    OpaqueShaded,
    Clipped,
    Other,
}
impl From<Display> for FaceQueryDisplay {
    fn from(v: Display) -> Self {
        match v {
            Display::OpaqueShaded => Self::OpaqueShaded,
            Display::Clipped => Self::Clipped,
            Display::Other => Self::Other,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct RayPoint(Vec3);
impl<'de> Deserialize<'de> for RayPoint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Record {
            x: f64,
            y: f64,
            z: f64,
        }
        struct Point;
        impl<'de> Visitor<'de> for Point {
            type Value = RayPoint;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a named finite world-metre point")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                let Record { x, y, z } = Record::deserialize(MapAccessDeserializer::new(map))?;
                if ![x, y, z].into_iter().all(f64::is_finite) {
                    return Err(de::Error::custom("nonfinite ray point"));
                }
                Ok(RayPoint(Vec3::new(x, y, z)))
            }
        }
        deserializer.deserialize_map(Point)
    }
}

pub(super) fn query(
    session: &KernelSessionV2,
    document: &str,
    revision: u64,
    view: CardinalView,
    near: RayPoint,
    far: RayPoint,
    display: Display,
) -> Value {
    let result = query_cardinal_face_hit(
        session,
        document,
        revision,
        view.into(),
        near.0,
        far.0,
        display.into(),
    );
    let (status, hit) = match result {
        FaceQueryResult::Hit(h) => (
            "hit",
            Some(json!({"entityId":h.entity_id,"bodyId":h.body,
            "faceId":h.face,"objectId":h.object_id})),
        ),
        FaceQueryResult::Miss => ("miss", None),
        FaceQueryResult::BlockedLocked => ("blockedLocked", None),
        FaceQueryResult::Ambiguous => ("ambiguous", None),
        FaceQueryResult::Unsupported => ("unsupported", None),
        FaceQueryResult::Stale => ("stale", None),
        FaceQueryResult::BudgetExceeded => ("budgetExceeded", None),
    };
    let mut answer = json!({"op":"query_cardinal_face_hit","status":status,
        "liveNativeSelectionStatus":"unavailable"});
    if let Some(hit) = hit {
        answer["hit"] = hit;
    }
    answer
}

#[cfg(test)]
#[path = "session_v2_face_query_tests.rs"]
mod tests;
