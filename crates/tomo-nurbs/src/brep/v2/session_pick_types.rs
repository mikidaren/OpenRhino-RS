//! Explicit picked curve edits. Chart directions are literal affine vectors,
//! not implicitly normalized approximate orthogonal frames.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickChartV2 {
    pub origin: Vec3,
    pub u_axis: Vec3,
    pub v_axis: Vec3,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PickCornerKindV2 {
    Fillet { radius: f64 },
    Chamfer { distance_a: f64, distance_b: f64 },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickCapV2 {
    None,
    Flat,
    Round,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PickDivideV2 {
    Count { count: usize },
    Length { length: f64 },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PickCurveEditV2 {
    Corner {
        first: EntityIdV2,
        second: EntityIdV2,
        pick_first: Vec3,
        pick_second: Vec3,
        chart: PickChartV2,
        corner: PickCornerKindV2,
        trim: bool,
        join: bool,
        extend: bool,
        output: EntityIdV2,
    },
    Split {
        target: EntityIdV2,
        cutters: Vec<EntityIdV2>,
        chart: PickChartV2,
        outputs: Vec<EntityIdV2>,
        keep_input: bool,
    },
    Trim {
        target: EntityIdV2,
        cutters: Vec<EntityIdV2>,
        chart: PickChartV2,
        picks: Vec<Vec3>,
        keep: bool,
        outputs: Vec<EntityIdV2>,
        keep_input: bool,
    },
    Extend {
        target: EntityIdV2,
        cutters: Vec<EntityIdV2>,
        chart: PickChartV2,
        end: KernelExtendEndV2,
        mode: KernelExtendModeV2,
    },
    Offset {
        sources: Vec<EntityIdV2>,
        chart: PickChartV2,
        closed: bool,
        pick: Vec3,
        distance: f64,
        corner: KernelOffsetCornerV2,
        both_sides: bool,
        cap: PickCapV2,
        outputs: Vec<EntityIdV2>,
    },
    Regions {
        sources: Vec<EntityIdV2>,
        chart: PickChartV2,
        picks: Vec<Vec3>,
        combine: bool,
        outputs: Vec<KernelCurveRegionIdsV2>,
    },
    FilletCorners {
        sources: Vec<EntityIdV2>,
        chart: PickChartV2,
        closed: bool,
        radius: f64,
        outputs: Vec<EntityIdV2>,
    },
    Close {
        target: EntityIdV2,
    },
    Simplify {
        target: EntityIdV2,
    },
    ProjectPlane {
        target: EntityIdV2,
        origin: Vec3,
        normal: Vec3,
        output: Option<EntityIdV2>,
    },
    ProjectFace {
        target: EntityIdV2,
        body: BodyId,
        face: super::super::FaceId,
        direction: Vec3,
        output: Option<EntityIdV2>,
    },
}
