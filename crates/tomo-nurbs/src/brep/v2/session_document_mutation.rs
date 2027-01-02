//! Live graph transitions share the geometry session's transaction/history.
//! Each operation is staged on a candidate graph and only then published.
use super::super::{KernelSessionErrorV2, RecordDelta};
use super::*;
use crate::brep::v2::{command::KernelCommandV2, BodyId, BrepBodyV2, ParameterRange, RigidPlacement};
#[path = "session_document_creation.rs"]
mod creation;
use creation::*;
#[path = "session_paint.rs"]
mod paint;
pub use paint::{PaintV2, PaintTargetV2};
pub(in crate::brep::v2) use creation::{loft_sections, named_profile};
pub use creation::{
    AuthoredLayerCreateBatchV2, AuthoredLayerObjectV2, AuthoredLoftSectionV2, AuthoredProfileV2,
};
use tomo_geom::Vec3;

/// The bounded native primitives admitted by the authored-layer transaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    remote = "Self",
    tag = "type",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum AuthoredPrimitiveV2 {
    Point {
        id: EntityIdV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        point: Vec3,
    },
    Line {
        id: EntityIdV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        start: Vec3,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        end: Vec3,
    },
    // Exactly one native degree-one curve, using the same bounded named
    // point reader and canonical creator as ordinary Polyline commands.
    Polyline {
        id: EntityIdV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::curve_points")]
        points: Vec<Vec3>,
        closed: bool,
    },
    Rectangle {
        id: EntityIdV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        width: f64,
        height: f64,
    },
    Circle {
        id: EntityIdV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        radius: f64,
    },
    Arc {
        id: EntityIdV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        radius: f64,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::parameter_range")]
        angles: ParameterRange,
    },
    NurbsCurve {
        id: EntityIdV2,
        degree: usize,
        #[serde(deserialize_with = "curve_knots")]
        knots: Vec<f64>,
        #[serde(deserialize_with = "curve_controls")]
        controls: Vec<[f64; 4]>,
        closed: bool,
    },
    Cylinder {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        radius: f64,
        height: f64,
    },
    Sphere {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        radius: f64,
    },
    Cone {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        radius: f64,
        height: f64,
    },
    Torus {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        major_radius: f64,
        minor_radius: f64,
    },
    Tube {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        outer_radius: f64,
        inner_radius: f64,
        height: f64,
    },
    TruncatedCone {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        bottom_radius: f64,
        top_radius: f64,
        height: f64,
    },
    Pyramid {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        sides: u32,
        radius: f64,
        height: f64,
        top_radius: f64,
    },
    Ellipsoid {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        radius_x: f64,
        radius_y: f64,
        radius_z: f64,
    },
    Paraboloid {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        radius: f64,
        height: f64,
    },
    PipeEntity {
        id: BodyId,
        rail: EntityIdV2,
        radius_start: f64,
        radius_end: f64,
        #[serde(default)]
        cap: crate::brep::v2::extra_primitives::PipeCapV2,
    },
    PlanarSrf {
        id: BodyId,
        #[serde(deserialize_with = "named_profile")]
        profile: AuthoredProfileV2,
    },
    ExtrudeProfile {
        id: BodyId,
        #[serde(deserialize_with = "named_profile")]
        profile: AuthoredProfileV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        displacement: Vec3,
    },
    ExtrudeCenteredCurve {
        id: BodyId,
        source: EntityIdV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        direction: Vec3,
        distance: f64,
    },
    ExtrudeProfileOptions {
        id: BodyId,
        #[serde(deserialize_with = "named_profile")]
        profile: AuthoredProfileV2,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")]
        direction: Vec3,
        distance: f64,
        both_sides: bool,
    },
    Sweep1 {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::curve3")]
        rail: crate::brep::v2::Curve3D,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::curve3")]
        profile: crate::brep::v2::Curve3D,
    },
    Sweep2 {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::curve3")]
        rail1: crate::brep::v2::Curve3D,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::curve3")]
        rail2: crate::brep::v2::Curve3D,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::curve3")]
        section: crate::brep::v2::Curve3D,
    },
    LoftSections {
        id: BodyId,
        #[serde(deserialize_with = "loft_sections")]
        sections: Vec<AuthoredLoftSectionV2>,
    },
    Box {
        id: BodyId,
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::placement")]
        placement: RigidPlacement,
        width: f64,
        depth: f64,
        height: f64,
    },
    BoxMm {
        id: BodyId,
        origin_mm: [i64; 3],
        size_mm: [i64; 3],
    },
}

impl AuthoredPrimitiveV2 {
    pub(in crate::brep::v2::session) fn prepare(
        self,
        session: &KernelSessionV2,
    ) -> Result<Option<EntityEdit>> {
        let command = match self {
            Self::Point { id, point } => KernelCommandV2::Point { id, point },
            Self::Line { id, start, end } => KernelCommandV2::Line { id, start, end },
            Self::Polyline { id, points, closed } => {
                KernelCommandV2::Polyline { id, points, closed }
            }
            Self::Rectangle {
                id,
                placement,
                width,
                height,
            } => KernelCommandV2::Rectangle {
                id,
                placement,
                width,
                height,
            },
            Self::Circle {
                id,
                placement,
                radius,
            } => KernelCommandV2::Circle {
                id,
                placement,
                radius,
            },
            Self::Arc {
                id,
                placement,
                radius,
                angles,
            } => KernelCommandV2::Arc {
                id,
                placement,
                radius,
                angles,
            },
            Self::NurbsCurve {
                id,
                degree,
                knots,
                controls,
                closed,
            } => KernelCommandV2::NurbsCurve {
                id,
                degree,
                knots,
                controls,
                closed,
            },
            Self::Cylinder {
                id,
                placement,
                radius,
                height,
            } => KernelCommandV2::Cylinder {
                id,
                placement,
                radius,
                height,
            },
            Self::Sphere {
                id,
                placement,
                radius,
            } => KernelCommandV2::Sphere {
                id,
                placement,
                radius,
            },
            Self::Cone {
                id,
                placement,
                radius,
                height,
            } => KernelCommandV2::Cone {
                id,
                placement,
                radius,
                height,
            },
            Self::Torus {
                id,
                placement,
                major_radius,
                minor_radius,
            } => KernelCommandV2::Torus {
                id,
                placement,
                major_radius,
                minor_radius,
            },
            Self::Tube {
                id,
                placement,
                outer_radius,
                inner_radius,
                height,
            } => KernelCommandV2::Tube {
                id,
                placement,
                outer_radius,
                inner_radius,
                height,
            },
            Self::TruncatedCone {
                id,
                placement,
                bottom_radius,
                top_radius,
                height,
            } => KernelCommandV2::TruncatedCone {
                id,
                placement,
                bottom_radius,
                top_radius,
                height,
            },
            Self::Pyramid {
                id,
                placement,
                sides,
                radius,
                height,
                top_radius,
            } => KernelCommandV2::Pyramid {
                id,
                placement,
                sides,
                radius,
                height,
                top_radius,
            },
            Self::Ellipsoid {
                id,
                placement,
                radius_x,
                radius_y,
                radius_z,
            } => KernelCommandV2::Ellipsoid {
                id,
                placement,
                radius_x,
                radius_y,
                radius_z,
            },
            Self::Paraboloid {
                id,
                placement,
                radius,
                height,
            } => KernelCommandV2::Paraboloid {
                id,
                placement,
                radius,
                height,
            },
            Self::PipeEntity {
                id,
                rail,
                radius_start,
                radius_end,
                cap,
            } => KernelCommandV2::PipeEntity {
                id,
                rail,
                radius_start,
                radius_end,
                cap,
            },
            Self::PlanarSrf { id, profile } => return session.body_insert(profile.planar_srf(id)?),
            Self::ExtrudeProfile {
                id,
                profile,
                displacement,
            } => return session.body_insert(profile.extrude(id, displacement)?),
            Self::ExtrudeCenteredCurve { id, source, direction, distance } =>
                return session.prepare_centered_curve_body(id, source, direction, distance),
            Self::ExtrudeProfileOptions {
                id,
                profile,
                direction,
                distance,
                both_sides,
            } => {
                return session
                    .body_insert(profile.extrude_options(id, direction, distance, both_sides)?);
            }
            Self::Sweep1 {
                id,
                placement,
                rail,
                profile,
            } => KernelCommandV2::Sweep1 {
                id,
                placement,
                rail,
                profile,
            },
            Self::Sweep2 {id,placement,rail1,rail2,section} =>
                KernelCommandV2::Sweep2 {id,placement,rail1,rail2,section},
            Self::LoftSections { id, sections } => {
                return session.body_insert(create_authored_loft(id, sections)?)
            }
            Self::Box {
                id,
                placement,
                width,
                depth,
                height,
            } => KernelCommandV2::Box {
                id,
                placement,
                width,
                depth,
                height,
            },
            Self::BoxMm {
                id,
                origin_mm,
                size_mm,
            } => KernelCommandV2::BoxMm {
                id,
                origin_mm,
                size_mm,
            },
        };
        session.prepare(command)
    }
}

/// Geometry and authored identity are created on an existing, editable layer
/// in one transaction, rather than publishing a loose root before attachment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", deny_unknown_fields)]
pub struct AuthoredLayerCreateV2 {
    pub layer: DocumentIdV2,
    pub object_id: DocumentIdV2,
    pub geometry: AuthoredPrimitiveV2,
}

/// A root layer selected in the workspace and its first authored primitive.
/// Both are installed or undone together; no separate layer edit is submitted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoredNewLayerCreateV2 {
    pub layer: DocumentLayerV2,
    pub object_id: DocumentIdV2,
    pub geometry: AuthoredPrimitiveV2,
}

fn named_new_layer_create<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<AuthoredNewLayerCreateV2, D::Error> {
    Named::<AuthoredNewLayerCreateV2>::deserialize(d).map(|n| n.0)
}

fn named_new_layer_batch<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<(DocumentLayerV2, Vec<AuthoredLayerObjectV2>), D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Batch {
        layer: DocumentLayerV2,
        #[serde(deserialize_with = "creation::objects")]
        objects: Vec<AuthoredLayerObjectV2>,
    }
    let Named(Batch { layer, objects }) = Named::deserialize(d)?;
    Ok((layer, objects))
}

impl Serialize for AuthoredPrimitiveV2 {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        AuthoredPrimitiveV2::serialize(self, serializer)
    }
}
impl<'de> Deserialize<'de> for AuthoredPrimitiveV2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Named;
        impl<'de> Visitor<'de> for Named {
            type Value = AuthoredPrimitiveV2;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a named authored primitive object")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                AuthoredPrimitiveV2::deserialize(MapAccessDeserializer::new(map))
            }
        }
        deserializer.deserialize_map(Named)
    }
}

impl Serialize for AuthoredLayerCreateV2 {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        AuthoredLayerCreateV2::serialize(self, serializer)
    }
}
impl<'de> Deserialize<'de> for AuthoredLayerCreateV2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Named;
        impl<'de> Visitor<'de> for Named {
            type Value = AuthoredLayerCreateV2;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a named authored layer creation object")
            }
            fn visit_map<M: MapAccess<'de>>(
                self,
                map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                AuthoredLayerCreateV2::deserialize(MapAccessDeserializer::new(map))
            }
        }
        deserializer.deserialize_map(Named)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "edit",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum DocumentEditV2 {
    Initialize(DocumentLayerV2),
    CreateMaterial(DocumentMaterialV2),
    Paint(PaintV2),
    CreateOnLayer(AuthoredLayerCreateV2),
    CreateOnNewLayer(#[serde(deserialize_with = "named_new_layer_create")] AuthoredNewLayerCreateV2),
    CreateOnLayerBatch(AuthoredLayerCreateBatchV2),
    #[serde(deserialize_with = "named_new_layer_batch")]
    CreateOnNewLayerBatch { layer: DocumentLayerV2, objects: Vec<AuthoredLayerObjectV2> },
    Attach(Vec<DocumentObjectV2>),
    Layer(Vec<LayerEditV2>),
    Properties(Vec<DocumentPropertyEditV2>),
    /// Bind selected existing model roots and hide or lock them in the same history entry.
    BindAndSetMode {
        initialize: Option<DocumentLayerV2>,
        attachments: Vec<DocumentObjectV2>,
        targets: Vec<DocumentIdV2>,
        mode: DocumentObjectModeV2,
    },
    /// Bind selected existing model roots and group them in one history entry.
    BindAndGroup {
        initialize: Option<DocumentLayerV2>,
        attachments: Vec<DocumentObjectV2>,
        group: DocumentGroupV2,
    },
    /// Bind only the selected existing roots, define a Block and insert its
    /// first occurrence in one geometry/document history entry.
    BindAndBlock {
        initialize: Option<DocumentLayerV2>,
        attachments: Vec<DocumentObjectV2>,
        block: BlockEditV2,
    },
    /// Promote the implicit Default layer and bind its existing unowned roots atomically.
    BindAndColorLayer {
        provision: Option<DocumentLayerV2>,
        new_layer: Option<DocumentLayerV2>,
        attachments: Vec<DocumentObjectV2>,
        id: DocumentIdV2,
        color: [u8; 3],
    },
    Ifc(Vec<IfcAssignment>),
    Group(GroupEditV2),
    Block(BlockEditV2),
    /// Delete selected authored root objects/instances and prune group links.
    Remove(Vec<DocumentIdV2>),
}

fn empty_graph(layer: DocumentLayerV2) -> DocumentGraphV2 {
    DocumentGraphV2 {
        schema: DocumentGraphSchemaV2::V1,
        unit_system: 4,
        metres_per_unit: 1.0,
        source_omissions: vec![],
        layers: vec![layer],
        materials: vec![],
        groups: vec![],
        definitions: vec![],
        objects: vec![],
        instances: vec![],
    }
}

/// The former implicit Default layer may be authored together with all existing roots.
pub(in crate::brep::v2::session) fn initial_bound_default_layer_graph(
    graph: &DocumentGraphV2,
    live_count: usize,
    is_live: impl Fn(&EntityIdV2) -> bool,
) -> bool {
    let Some(layer) = graph.layers.first() else { return false; };
    if graph.layers.len() > 2 || graph.layers.get(1).is_some_and(|other| {
        other.name.eq_ignore_ascii_case("Default") || other.parent.is_some() || other.material.is_some()
    }) { return false; }
    graph.unit_system == 4
        && graph.metres_per_unit == 1.0
        && graph.source_omissions.is_empty()
        && graph.materials.is_empty()
        && graph.groups.is_empty()
        && graph.definitions.is_empty()
        && graph.instances.is_empty()
        && layer.name.eq_ignore_ascii_case("Default")
        && layer.parent.is_none()
        && layer.visible
        && !layer.locked
        && layer.material.is_none()
        && graph.objects.len() == live_count
        && graph.objects.iter().all(|row| {
            row.mode == DocumentObjectModeV2::Normal
                && row.layer == layer.id
                && row.name.is_empty()
                && matches!(row.owner, DocumentOwnerV2::Model)
                && row.material.is_none()
                && row.material_source == DocumentMaterialSourceV2::Layer
                && matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id } if is_live(id))
        })
}

/// The initial graph shape produced by one Hide/Lock on unbound native roots.
pub(in crate::brep::v2::session) fn initial_bound_mode_graph(
    graph: &DocumentGraphV2,
    is_live: impl Fn(&EntityIdV2) -> bool,
) -> bool {
    let ([layer], Some(first)) = (graph.layers.as_slice(), graph.objects.first()) else {
        return false;
    };
    graph.unit_system == 4
        && graph.metres_per_unit == 1.0
        && graph.source_omissions.is_empty()
        && graph.materials.is_empty()
        && graph.groups.is_empty()
        && graph.definitions.is_empty()
        && graph.instances.is_empty()
        && layer.parent.is_none()
        && layer.visible
        && !layer.locked
        && layer.material.is_none()
        && matches!(first.mode, DocumentObjectModeV2::Hidden | DocumentObjectModeV2::Locked)
        && graph.objects.len() <= MAX_AUTHORED_MODEL_ROOTS
        && graph.objects.iter().all(|row| {
            row.mode == first.mode
                && row.layer == layer.id
                && matches!(row.owner, DocumentOwnerV2::Model)
                && row.material.is_none()
                && row.material_source == DocumentMaterialSourceV2::Layer
                && matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id } if is_live(id))
        })
}

/// The only grouped graph that can be introduced by an initial mutation.
pub(in crate::brep::v2::session) fn initial_bound_group_graph(
    graph: &DocumentGraphV2,
    is_live: impl Fn(&EntityIdV2) -> bool,
) -> bool {
    let ([layer], [group]) = (graph.layers.as_slice(), graph.groups.as_slice()) else {
        return false;
    };
    graph.unit_system == 4
        && graph.metres_per_unit == 1.0
        && graph.source_omissions.is_empty()
        && graph.materials.is_empty()
        && graph.definitions.is_empty()
        && graph.instances.is_empty()
        && layer.parent.is_none()
        && layer.visible
        && !layer.locked
        && layer.material.is_none()
        && !graph.objects.is_empty()
        && group.members.len() == graph.objects.len()
        && group.members.iter().collect::<BTreeSet<_>>()
            == graph.objects.iter().map(|row| &row.id).collect()
        && graph.objects.iter().all(|row| {
            row.mode == DocumentObjectModeV2::Normal
                && row.layer == layer.id
                && matches!(row.owner, DocumentOwnerV2::Model)
                && row.material.is_none()
                && row.material_source == DocumentMaterialSourceV2::Layer
                && matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id } if is_live(id))
        })
}

fn attach_root_objects(
    session: &KernelSessionV2,
    graph: &mut DocumentGraphV2,
    rows: Vec<DocumentObjectV2>,
) -> Result<()> {
    if rows.is_empty() || rows.len() > MAX_ROWS {
        return Err(invalid("invalid document attachment count").into());
    }
    for row in rows {
        if !matches!(row.owner, DocumentOwnerV2::Model)
            || !matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id } if session.entity(id).is_some())
        {
            return Err(invalid("attachment must refer to existing root geometry").into());
        }
        graph.objects.push(row);
    }
    Ok(())
}

/// Validate the only layer-changing authored creation history: add one
/// writable root layer and exactly the normal model objects for the new entities.
pub(in crate::brep::v2::session) fn validate_layer_provision_transition(
    old: Option<&ValidatedDocumentV2>,
    new: &ValidatedDocumentV2,
    inserted: &BTreeSet<EntityIdV2>,
    removed: &BTreeSet<EntityIdV2>,
    updated: &BTreeSet<EntityIdV2>,
) -> Result<()> {
    let b = new.graph();
    let (base_layers, base_objects) = if let Some(old) = old {
        let a = old.graph();
        if b.schema != a.schema
            || b.unit_system != a.unit_system
            || b.metres_per_unit.to_bits() != a.metres_per_unit.to_bits()
            || b.source_omissions != a.source_omissions
            || b.materials != a.materials
            || b.groups != a.groups
            || b.definitions != a.definitions
            || b.instances != a.instances
        {
            return Err(invalid("layer provisioning changed unrelated document state").into());
        }
        (a.layers.as_slice(), a.objects.as_slice())
    } else {
        if b.schema != DocumentGraphSchemaV2::V1
            || b.unit_system != 4
            || b.metres_per_unit.to_bits() != 1.0f64.to_bits()
            || !b.source_omissions.is_empty()
            || !b.materials.is_empty()
            || !b.groups.is_empty()
            || !b.definitions.is_empty()
            || !b.instances.is_empty()
        {
            return Err(invalid("invalid initial layer provisioning graph").into());
        }
        (&[][..], &[][..])
    };
    let Some([layer]) = b.layers.strip_prefix(base_layers) else {
        return Err(invalid("layer provisioning must append exactly one layer").into());
    };
    let objects = b.objects.strip_prefix(base_objects)
        .ok_or_else(|| invalid("layer provisioning changed an existing object"))?;
    let bound = objects.iter().map(|object| {
        if object.layer != layer.id
            || object.owner != DocumentOwnerV2::Model
            || object.mode != DocumentObjectModeV2::Normal
            || !object.name.is_empty()
            || object.material.is_some()
            || object.material_source != DocumentMaterialSourceV2::Layer
        {
            return Err(invalid("layer provisioning requires a new normal model object"));
        }
        match &object.geometry {
            DocumentGeometryV2::SessionEntity { id } => Ok(id.clone()),
            _ => Err(invalid("layer provisioning requires a new session entity")),
        }
    }).collect::<std::result::Result<BTreeSet<_>, _>>()?;
    if !layer.visible
        || layer.locked
        || layer.parent.is_some()
        || layer.material.is_some()
        || base_layers.iter().any(|l| l.name.eq_ignore_ascii_case(&layer.name))
        || inserted.is_empty()
        || bound.len() != objects.len()
        || &bound != inserted
        || !removed.is_empty()
        || !updated.is_empty()
    {
        return Err(invalid("layer provisioning requires one new editable layer and exactly its new model entities").into());
    }
    Ok(())
}

pub(in crate::brep::v2::session) fn verify_live_bindings(
    graph: &ValidatedDocumentV2,
    live: &BTreeSet<EntityIdV2>,
) -> Result<()> {
    if !graph.model_ids.is_subset(live) {
        return Err(invalid("document graph refers to absent live geometry").into());
    }
    if graph.graph().objects.iter().any(|r| match &r.geometry {
        DocumentGeometryV2::DefinitionEntity { entity } => live.contains(&entity.id()),
        _ => false,
    }) {
        return Err(invalid("definition geometry collides with live model handle").into());
    }
    Ok(())
}

impl KernelSessionV2 {
    /// Insert bodies evaluated inside the native kernel on an authored layer.
    /// Their geometry and document rows share one batch history entry.
    pub fn import_bodies_on_layer_at(
        &mut self,
        expected_revision: u64,
        layer: DocumentIdV2,
        bodies: Vec<(DocumentIdV2, BrepBodyV2)>,
    ) -> Result<KernelReplyV2> {
        self.check_revision(expected_revision)?;
        let old = self.document.clone().ok_or_else(|| invalid("no authored layer graph"))?;
        let graph = old.graph().clone();
        self.import_bodies_to_layer_graph(expected_revision, Some(old), graph, layer, bodies)
    }

    /// Provision the intended layer with its evaluated Blueprint output batch.
    /// An empty or rejected batch must never publish a layer-only edit.
    pub fn import_bodies_on_new_layer_at(
        &mut self,
        expected_revision: u64,
        layer: DocumentLayerV2,
        bodies: Vec<(DocumentIdV2, BrepBodyV2)>,
    ) -> Result<KernelReplyV2> {
        self.check_revision(expected_revision)?;
        let old = self.document.clone();
        let id = layer.id.clone();
        let graph = match &old {
            Some(old) => {
                let mut graph = old.graph().clone();
                graph.layers.push(layer);
                graph
            }
            None => empty_graph(layer),
        };
        self.import_bodies_to_layer_graph(expected_revision, old, graph, id, bodies)
    }

    fn import_bodies_to_layer_graph(
        &mut self,
        expected_revision: u64,
        old: Option<Arc<ValidatedDocumentV2>>,
        mut graph: DocumentGraphV2,
        layer: DocumentIdV2,
        bodies: Vec<(DocumentIdV2, BrepBodyV2)>,
    ) -> Result<KernelReplyV2> {
        let state = layers::effective_layer_state(&graph, &layer)?;
        if !state.visible || state.locked {
            return Err(invalid("cannot create geometry on a hidden or locked layer").into());
        }
        let records = self.prepare_entity_batch(bodies.into_iter().map(|(id, body)| {
            graph.objects.push(DocumentObjectV2 {
                id,
                name: String::new(),
                owner: DocumentOwnerV2::Model,
                mode: DocumentObjectModeV2::Normal,
                layer: layer.clone(),
                material: None,
                material_source: DocumentMaterialSourceV2::Layer,
                geometry: DocumentGeometryV2::SessionEntity { id: EntityIdV2(body.id.0.clone()) },
            });
            KernelEntityV2::Body { body }
        }))?.records;
        let edit = self.finish_graph_mutation(old, graph, records, true)?
            .ok_or_else(|| invalid("no bodies to place on the layer"))?;
        let revision = advance(self.revision)?;
        let output = self.commit(edit, revision);
        Ok(KernelReplyV2 { base_revision: expected_revision, revision, output })
    }

    pub(in crate::brep::v2::session) fn check_document_id_reservation(
        &self,
        graph: &DocumentGraphV2,
    ) -> Result<()> {
        let prior = self
            .document
            .as_ref()
            .map(|g| graph_ids(g.graph()))
            .unwrap_or_default();
        let candidate = graph_ids(graph);
        let added: Vec<_> = candidate.difference(&prior).collect();
        if added.iter().any(|id| self.allocated_document.contains(*id))
            || self.allocated_document.len().saturating_add(added.len()) > MAX_LINKS
        {
            return Err(
                invalid("document UUID already retired or reservation budget exceeded").into(),
            );
        }
        Ok(())
    }

    pub(in crate::brep::v2::session) fn prepare_graph_mutation(
        &self,
        edit: DocumentEditV2,
    ) -> Result<Option<EntityEdit>> {
        let old = self.document.clone();
        let document_batch = matches!(
            &edit,
            DocumentEditV2::CreateOnLayer(_) | DocumentEditV2::CreateOnLayerBatch(_)
                | DocumentEditV2::CreateOnNewLayer(_) | DocumentEditV2::CreateOnNewLayerBatch { .. }
        );
        let mut records = Vec::new();
        let mut graph = match (&old, &edit) {
            (None, DocumentEditV2::Paint(PaintV2 { material: None, .. })) => return Ok(None),
            (None, DocumentEditV2::Paint(PaintV2 { initialize: Some(layer), .. }))
            | (None, DocumentEditV2::BindAndSetMode { initialize: Some(layer), .. })
            | (None, DocumentEditV2::BindAndGroup { initialize: Some(layer), .. })
            | (None, DocumentEditV2::BindAndBlock { initialize: Some(layer), .. })
            | (None, DocumentEditV2::BindAndColorLayer { provision: Some(layer), .. })
            | (None, DocumentEditV2::Initialize(layer))
            | (None, DocumentEditV2::CreateOnNewLayer(AuthoredNewLayerCreateV2 { layer, .. }))
            | (None, DocumentEditV2::CreateOnNewLayerBatch { layer, .. }) =>
                empty_graph(layer.clone()),
            (Some(_), DocumentEditV2::Initialize(_)
                | DocumentEditV2::BindAndSetMode { initialize: Some(_), .. }
                | DocumentEditV2::BindAndGroup { initialize: Some(_), .. }
                | DocumentEditV2::BindAndBlock { initialize: Some(_), .. }) => {
                return Err(invalid("document graph already initialized").into());
            }
            (Some(old), DocumentEditV2::BindAndColorLayer { provision: Some(layer), .. }) => {
                if old.graph().layers.iter().any(|l| l.name.eq_ignore_ascii_case("Default")) {
                    return Err(invalid("Default layer is already authored").into());
                }
                let mut graph = old.graph().clone();
                graph.layers.push(layer.clone());
                graph
            }
            (Some(old), DocumentEditV2::CreateOnNewLayer(AuthoredNewLayerCreateV2 { layer, .. }))
            | (Some(old), DocumentEditV2::CreateOnNewLayerBatch { layer, .. }) => {
                let mut graph = old.graph().clone();
                graph.layers.push(layer.clone());
                graph
            }
            (Some(old), _) => old.graph().clone(),
            (None, _) => return Err(invalid("initialize or import a document graph first").into()),
        };
        // Attach to this private candidate, never publish an intermediate
        // document revision. The ordinary native Block preparation below
        // performs the definition/occurrence/geometry consumption atomically.
        let edit = match edit {
            DocumentEditV2::BindAndBlock { attachments, block, .. } => {
                let payload = match &block {
                    BlockEditV2::DefineWithInitialInstance(p) | BlockEditV2::DefineAtBaseWithInitialInstance(p) => p,
                    _ => return Err(invalid("binding is only available for a new Block with its first occurrence").into()),
                };
                let selected: BTreeSet<_> = payload.model_objects.iter().collect();
                let mut occupied_ids = graph_ids(&graph);
                let mut bound_entities: BTreeSet<_> = graph.objects.iter().filter_map(|row| match &row.geometry {
                    DocumentGeometryV2::SessionEntity { id } => Some(id.clone()),
                    _ => None,
                }).collect();
                let initial_layer = old.is_none().then(|| &graph.layers[0]);
                if initial_layer.is_some_and(|layer| layer.parent.is_some() || !layer.visible || layer.locked || layer.material.is_some())
                    || initial_layer.is_some() && attachments.len() != selected.len()
                    || attachments.is_empty()
                    || attachments.iter().any(|row| {
                        !selected.contains(&row.id) || !occupied_ids.insert(row.id.clone())
                        || row.mode != DocumentObjectModeV2::Normal
                        || initial_layer.is_some_and(|layer| row.layer != layer.id)
                        || !matches!(&row.geometry, DocumentGeometryV2::SessionEntity { id } if bound_entities.insert(id.clone()))
                    })
                {
                    return Err(invalid("Block bindings must be fresh normal selected root objects on an authored writable layer").into());
                }
                attach_root_objects(self, &mut graph, attachments)?;
                DocumentEditV2::Block(block)
            }
            other => other,
        };
        match edit {
            DocumentEditV2::BindAndBlock { .. } => return Err(invalid("unstaged Block bindings").into()),
            DocumentEditV2::Ifc(rows) => return self.prepare_ifc(rows),
            DocumentEditV2::Initialize(_) => {}
            DocumentEditV2::CreateMaterial(material) => {
                if !material.face_bindings.is_empty() {
                    return Err(invalid("use paint to bind faces").into());
                }
                graph.materials.push(material);
            }
            DocumentEditV2::Paint(operation) => operation.apply(self, &mut graph)?,
            DocumentEditV2::CreateOnLayer(AuthoredLayerCreateV2 {
                layer,
                object_id,
                geometry,
            }) => {
                records = prepare_layer_creations(
                    self,
                    &mut graph,
                    layer,
                    vec![AuthoredLayerObjectV2 {
                        object_id,
                        geometry,
                    }],
                )?;
            }
            DocumentEditV2::CreateOnNewLayer(AuthoredNewLayerCreateV2 { layer, object_id, geometry }) => {
                records = prepare_layer_creations(
                    self, &mut graph, layer.id, vec![AuthoredLayerObjectV2 { object_id, geometry }],
                )?;
            }
            DocumentEditV2::CreateOnLayerBatch(AuthoredLayerCreateBatchV2 { layer, objects })
            | DocumentEditV2::CreateOnNewLayerBatch { layer: DocumentLayerV2 { id: layer, .. }, objects } => {
                records = prepare_layer_creations(self, &mut graph, layer, objects)?;
            }
            DocumentEditV2::Attach(rows) => attach_root_objects(self, &mut graph, rows)?,
            DocumentEditV2::BindAndSetMode { attachments, targets, mode, .. } => {
                if !matches!(mode, DocumentObjectModeV2::Hidden | DocumentObjectModeV2::Locked) {
                    return Err(invalid("binding mode must hide or lock selected roots").into());
                }
                let selected: BTreeSet<_> = targets.iter().collect();
                if attachments.iter().any(|row| {
                    row.mode != DocumentObjectModeV2::Normal || !selected.contains(&row.id)
                }) {
                    return Err(invalid("binding must belong to the requested mode change").into());
                }
                attach_root_objects(self, &mut graph, attachments)?;
                let edits: Vec<_> = targets.into_iter().map(|target| {
                    if mode == DocumentObjectModeV2::Hidden {
                        DocumentPropertyEditV2::SetVisibility { target, visible: false }
                    } else {
                        DocumentPropertyEditV2::SetLocked { target, locked: true }
                    }
                }).collect();
                properties::apply_property_edits(&mut graph, &edits)?;
                if old.is_none() && !initial_bound_mode_graph(&graph, |id| self.entity(id).is_some()) {
                    return Err(invalid("initial bindings must be on the new root layer").into());
                }
            }
            DocumentEditV2::BindAndGroup { attachments, group, .. } => {
                let members: BTreeSet<_> = group.members.iter().collect();
                if attachments.iter().any(|row| !members.contains(&row.id)) {
                    return Err(invalid("binding must belong to the requested group").into());
                }
                attach_root_objects(self, &mut graph, attachments)?;
                let DocumentGroupV2 { id, name, members } = group;
                GroupEditV2::Group { id, name, members }.apply(&mut graph)?;
                if old.is_none() && !initial_bound_group_graph(&graph, |id| self.entity(id).is_some()) {
                    return Err(invalid("initial group bindings must be on the new root layer").into());
                }
            }
            DocumentEditV2::BindAndColorLayer { provision, new_layer, attachments, id, color } => {
                if provision.as_ref().is_some_and(|p| {
                    !p.name.eq_ignore_ascii_case("Default") || p.parent.is_some()
                        || p.material.is_some() || !p.visible || p.locked
                }) {
                    return Err(invalid("invalid implicit Default layer").into());
                }
                if let Some(layer) = new_layer {
                    if layer.id != id || layer.parent.is_some() || layer.material.is_some()
                        || layer.name.eq_ignore_ascii_case("Default")
                        || graph.layers.iter().any(|l| l.name.eq_ignore_ascii_case(&layer.name))
                    {
                        return Err(invalid("invalid new color layer").into());
                    }
                    layers::apply_layer_edits(&mut graph, &[LayerEditV2::Create { layer }])?;
                }
                let layer = graph.layers.iter().find(|layer| layer.id == id)
                    .ok_or_else(|| invalid("unknown layer ID"))?;
                let default = graph.layers.iter().find(|layer| layer.name.eq_ignore_ascii_case("Default"));
                let expected: BTreeSet<_> = self.entities.keys().filter(|entity| {
                    old.as_ref().is_none_or(|prior| !prior.model_ids.contains(*entity))
                }).cloned().collect();
                let actual: BTreeSet<_> = attachments.iter().filter_map(|row| {
                    if default.is_none_or(|layer| row.layer != layer.id)
                        || row.mode != DocumentObjectModeV2::Normal
                        || !matches!(row.owner, DocumentOwnerV2::Model) || !row.name.is_empty()
                        || row.material.is_some() || row.material_source != DocumentMaterialSourceV2::Layer
                    { return None; }
                    match &row.geometry {
                        DocumentGeometryV2::SessionEntity { id } => Some(id.clone()),
                        _ => None,
                    }
                }).collect();
                if actual != expected || actual.len() != attachments.len() {
                    return Err(invalid("Default layer promotion must bind exactly all unowned roots").into());
                }
                let appearance = LayerEditV2::SetAppearance {
                    id, color: [color[0], color[1], color[2], layer.color[3]],
                    plot_color: layer.plot_color, plot_weight_mm: layer.plot_weight_mm,
                    expanded: layer.expanded,
                };
                if !attachments.is_empty() {
                    attach_root_objects(self, &mut graph, attachments)?;
                }
                layers::apply_layer_edits(&mut graph, &[appearance])?;
                if old.is_none() && !initial_bound_default_layer_graph(&graph, self.entities.len(), |id| self.entity(id).is_some()) {
                    return Err(invalid("initial Default layer bindings are invalid").into());
                }
            }
            DocumentEditV2::Layer(edits) => layers::apply_layer_edits(&mut graph, &edits)?,
            DocumentEditV2::Properties(edits) => {
                properties::apply_property_edits(&mut graph, &edits)?
            }
            DocumentEditV2::Group(edit) => edit.apply(&mut graph)?,
            DocumentEditV2::Block(edit) => {
                let delta = match edit {
                    BlockEditV2::AssembleBlocks { blocks, groups } => {
                        blocks::prepare_block_assembly(self, &mut graph, blocks, groups)?
                    }
                    other => blocks::prepare_block_edit(self, &mut graph, other)?,
                };
                for id in delta.removed {
                    let before = self
                        .entities
                        .get(&id)
                        .cloned()
                        .ok_or_else(|| KernelSessionErrorV2::MissingEntity(id.clone()))?;
                    records.push(RecordDelta {
                        id,
                        before: Some(before),
                        after: None,
                    });
                }
                for (id, entity) in delta.added {
                    if id != entity.id() {
                        return Err(invalid("block geometry delta identity mismatch").into());
                    }
                    let staged = self.prepare_entity_batch(std::iter::once(entity))?;
                    records.extend(staged.records);
                }
            }
            DocumentEditV2::Remove(ids) => {
                let targets: BTreeSet<_> = ids.iter().collect();
                if targets.is_empty() || targets.len() != ids.len() || targets.len() > MAX_ROWS {
                    return Err(invalid("invalid document removal selection").into());
                }
                for id in &ids {
                    let (mode, layer, owner) = if let Some(row) =
                        graph.objects.iter().find(|o| &o.id == id)
                    {
                        let DocumentGeometryV2::SessionEntity { id: geometry_id } = &row.geometry
                        else {
                            return Err(invalid(
                                "cannot remove definition geometry by root removal",
                            )
                            .into());
                        };
                        let before = self.entities.get(geometry_id).cloned().ok_or_else(|| {
                            KernelSessionErrorV2::MissingEntity(geometry_id.clone())
                        })?;
                        records.push(RecordDelta {
                            id: geometry_id.clone(),
                            before: Some(before),
                            after: None,
                        });
                        (&row.mode, &row.layer, &row.owner)
                    } else if let Some(row) = graph.instances.iter().find(|o| &o.id == id) {
                        (&row.mode, &row.layer, &row.owner)
                    } else {
                        return Err(invalid("document removal target missing").into());
                    };
                    if !matches!(owner, DocumentOwnerV2::Model)
                        || *mode == DocumentObjectModeV2::Locked
                        || layers::effective_layer_state(&graph, layer)?.locked
                    {
                        return Err(invalid("locked or definition-owned removal target").into());
                    }
                }
                graph.objects.retain(|row| !targets.contains(&row.id));
                for mat in &mut graph.materials {
                    mat.face_bindings.retain(|(object,_)| !targets.contains(object));
                }
                graph.instances.retain(|row| !targets.contains(&row.id));
                for group in &mut graph.groups {
                    group.members.retain(|id| !targets.contains(id));
                }
            }
        }
        self.finish_graph_mutation(old, graph, records, document_batch)
    }

    fn finish_graph_mutation(
        &self,
        old: Option<Arc<ValidatedDocumentV2>>,
        graph: DocumentGraphV2,
        records: Vec<RecordDelta>,
        document_batch: bool,
    ) -> Result<Option<EntityEdit>> {
        let candidate = ValidatedDocumentV2::build(graph)?;
        self.check_document_id_reservation(candidate.graph())?;
        if old.as_ref().is_some_and(|o| o.graph() == candidate.graph()) && records.is_empty() {
            return Ok(None);
        }
        let mut live: BTreeSet<_> = self.entities.keys().cloned().collect();
        let mut touched = BTreeSet::new();
        for record in &records {
            if !touched.insert(&record.id) {
                return Err(invalid("duplicate geometry delta identity").into());
            }
            if record.after.is_some() {
                live.insert(record.id.clone());
            } else {
                live.remove(&record.id);
            }
        }
        verify_live_bindings(&candidate, &live)?;
        if document_batch {
            let inserted = records.iter().map(|r| r.id.clone()).collect();
            let none = BTreeSet::new();
            if let Some(prior) = old.as_ref().filter(|g| g.graph().layers == candidate.graph().layers) {
                super::super::session_batch::validate_batch_document_transition(
                    prior, &candidate, &inserted, &none, &none,
                )?;
            } else {
                validate_layer_provision_transition(old.as_deref(), &candidate, &inserted, &none, &none)?;
            }
        }
        Ok(Some(EntityEdit {
            records,
            authored_evolution: None,
            document: Some(Arc::new(candidate)),
            document_before: old,
            document_mutation: true,
            document_batch,
            mixed_witness: None,
        }))
    }
}

#[cfg(test)]
#[path = "session_document_mutation_tests.rs"]
mod tests;
