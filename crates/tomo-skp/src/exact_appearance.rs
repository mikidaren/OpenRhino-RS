//! Definition-local paint and tag bindings. Painting a placement never mutates
//! its reusable definition. Front and back independently inherit the nearest
//! painted enclosing placement; an unpainted back never borrows the front.
use openskp::create::{FaceOptions, InstanceOptions};
use openskp::create_vff::VffBuilder;
use openskp::model::{Definition, SkpModel};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkpAppearanceMaterial {
    pub name: String,
    pub rgba: [u8; 4],
    /// Separate SKP opacity factor, not multiplied into the original RGBA.
    pub opacity: f64,
    pub textured: bool,
    pub colorized: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkpAppearanceTag {
    pub name: String,
    pub color: [u8; 3],
    pub hidden: bool,
    pub line_style: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkpFaceAppearance {
    pub front: Option<usize>,
    pub back: Option<usize>,
    pub tag: Option<String>,
    pub tag_id: Option<i64>,
    pub has_uv: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkpPlacementAppearance {
    pub definition: i64,
    pub material: Option<usize>,
    pub tag: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkpDefinitionAppearance {
    pub faces: BTreeMap<i64, SkpFaceAppearance>,
    pub instances: Vec<SkpPlacementAppearance>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SkpAppearanceDocument {
    pub materials: Vec<SkpAppearanceMaterial>,
    pub tags: Vec<SkpAppearanceTag>,
    pub root: SkpDefinitionAppearance,
    pub definitions: BTreeMap<i64, SkpDefinitionAppearance>,
    pub default_front: Option<[u8; 3]>,
    pub default_back: Option<[u8; 3]>,
    pub color_by_tag: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkpEffectiveAppearance {
    pub front: Option<usize>,
    pub back: Option<usize>,
    pub tag: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SkpAppearanceError {
    #[error("missing material {0}")]
    MissingMaterial(i64),
    #[error("missing or ambiguous definition at placement {index} in {owner:?}")]
    MissingPlacementTarget { owner: Option<i64>, index: usize },
    #[error("invalid face or placement path")]
    MissingEntity,
    #[error("cyclic occurrence path")]
    Cycle,
    #[error("unsupported appearance: {0}")]
    Unsupported(String),
    #[error("invalid SketchUp source: {0}")]
    Parse(String),
    #[error("native SketchUp writer: {0}")]
    Writer(String),
}

fn tag(name: &str) -> Option<String> {
    (!name.is_empty() && name != "Layer0").then(|| name.to_owned())
}
/// Inspect already decoded native SKP records. This projection does not
/// flatten placements, tessellate faces, or interpret missing paint as RGB.
pub fn skp_appearance_model(m: &SkpModel) -> Result<SkpAppearanceDocument, SkpAppearanceError> {
    let mut guids = BTreeMap::new();
    for (&id, d) in &m.definitions {
        if !d.guid.is_empty() {
            guids
                .entry(&d.guid)
                .and_modify(|v| *v = None)
                .or_insert(Some(id));
        }
    }
    let paint = |id: Option<i64>| {
        id.map(|id| {
            m.material_index(id)
                .ok_or(SkpAppearanceError::MissingMaterial(id))
        })
        .transpose()
    };
    let read = |owner, d: &Definition| -> Result<_, SkpAppearanceError> {
        let mut a = SkpDefinitionAppearance::default();
        for (&id, f) in &d.faces {
            a.faces.insert(
                id,
                SkpFaceAppearance {
                    front: paint(f.material_id)?,
                    back: paint(f.back_material_id)?,
                    tag: tag(&f.layer),
                    tag_id: f.layer_id,
                    has_uv: f.uv_projected
                        || f.uv_projected_back
                        || f.uv_transform.is_some()
                        || f.uv_transform_back.is_some(),
                },
            );
        }
        for (index, i) in d.instances.iter().enumerate() {
            let definition = i
                .ref_idx
                .filter(|k| m.definitions.contains_key(k))
                .or_else(|| guids.get(&i.guid).copied().flatten())
                .ok_or(SkpAppearanceError::MissingPlacementTarget { owner, index })?;
            a.instances.push(SkpPlacementAppearance {
                definition,
                material: paint(i.material_id)?,
                tag: tag(&i.layer),
            });
        }
        Ok(a)
    };
    Ok(SkpAppearanceDocument {
        materials: m
            .materials
            .iter()
            .map(|v| SkpAppearanceMaterial {
                name: v.name.clone(),
                rgba: v.color,
                opacity: v.transparency,
                textured: v.texture.is_some(),
                colorized: v.colorized,
            })
            .collect(),
        tags: m
            .layers
            .iter()
            .map(|v| SkpAppearanceTag {
                name: v.name.clone(),
                color: v.color,
                hidden: v.hidden,
                line_style: v.line_style.clone(),
            })
            .collect(),
        root: read(None, m.root())?,
        definitions: m
            .definitions
            .iter()
            .map(|(&id, d)| Ok((id, read(Some(id), d)?)))
            .collect::<Result<_, SkpAppearanceError>>()?,
        default_front: m.face_front_color,
        default_back: m.face_back_color,
        color_by_tag: m.color_by_tag,
    })
}
pub fn read_skp_appearance(bytes: &[u8]) -> Result<SkpAppearanceDocument, SkpAppearanceError> {
    if !crate::is_skp_bytes(bytes) {
        return Err(SkpAppearanceError::Parse("not an SKP".into()));
    }
    let model = openskp::parse_skp(bytes, &Default::default())
        .map_err(|e| SkpAppearanceError::Parse(e.to_string()))?;
    skp_appearance_model(&model)
}
impl SkpAppearanceDocument {
    /// Path is a sequence of definition-local placement indices, from root.
    pub fn resolve_face(
        &self,
        path: &[usize],
        face: i64,
    ) -> Result<SkpEffectiveAppearance, SkpAppearanceError> {
        let mut d = &self.root;
        let (mut inherited, mut inherited_tag) = (None, None);
        let mut visited = BTreeSet::new();
        for &i in path {
            let i = d
                .instances
                .get(i)
                .ok_or(SkpAppearanceError::MissingEntity)?;
            if !visited.insert(i.definition) {
                return Err(SkpAppearanceError::Cycle);
            }
            inherited = i.material.or(inherited);
            if i.tag.is_some() {
                inherited_tag = i.tag.as_ref();
            }
            d = self
                .definitions
                .get(&i.definition)
                .ok_or(SkpAppearanceError::MissingEntity)?;
        }
        let f = d
            .faces
            .get(&face)
            .ok_or(SkpAppearanceError::MissingEntity)?;
        ensure_named_tag(f)?;
        Ok(SkpEffectiveAppearance {
            front: f.front.or(inherited),
            back: f.back.or(inherited),
            tag: f.tag.as_ref().or(inherited_tag).cloned(),
        })
    }
}
fn ensure_named_tag(f: &SkpFaceAppearance) -> Result<(), SkpAppearanceError> {
    if f.tag.is_none() && f.tag_id.is_some_and(|id| id != 0) {
        return Err(SkpAppearanceError::Unsupported(format!(
            "unresolved native tag id {:?}",
            f.tag_id
        )));
    }
    Ok(())
}
/// Writer-local material and tag handles, never serialized as source IDs.
/// Apply to authored (not resolved) records so other placements of a shared
/// definition can retain different paint overrides.
pub struct SkpAppearanceHandles {
    materials: Vec<i32>,
    tags: BTreeMap<String, i32>,
}
impl SkpAppearanceDocument {
    /// Register solid paint and named tags on a fresh VFF writer. Does not
    /// transfer model display styles, scene visibility or attribute dictionaries.
    pub fn write_palette(
        &self,
        b: &mut VffBuilder,
    ) -> Result<SkpAppearanceHandles, SkpAppearanceError> {
        let mut names = BTreeSet::new();
        for m in &self.materials {
            if m.rgba[3] != 255
                || m.textured
                || m.colorized
                || !m.opacity.is_finite()
                || !(0.0..=1.).contains(&m.opacity)
                || !names.insert(&m.name)
            {
                return Err(SkpAppearanceError::Unsupported(format!(
                    "material {:?}",
                    m.name
                )));
            }
        }
        let mut tag_names = BTreeSet::new();
        for t in &self.tags {
            if !t.line_style.is_empty() || !tag_names.insert(&t.name) {
                return Err(SkpAppearanceError::Unsupported(format!("tag {:?}", t.name)));
            }
        }
        let writer = |e: openskp::create::SkpWriteError| SkpAppearanceError::Writer(e.to_string());
        let materials = self
            .materials
            .iter()
            .map(|m| {
                b.add_material(&m.name, &m.rgba, Some(m.opacity), &[])
                    .map_err(writer)
            })
            .collect::<Result<_, _>>()?;
        let mut tags = BTreeMap::new();
        for t in &self.tags {
            if tag(&t.name).is_some() {
                tags.insert(
                    t.name.clone(),
                    b.add_layer(&t.name, Some(&t.color), t.hidden, &[])
                        .map_err(writer)?,
                );
            }
        }
        Ok(SkpAppearanceHandles { materials, tags })
    }
}
impl SkpAppearanceHandles {
    fn paint(&self, i: Option<usize>) -> Result<Option<i32>, SkpAppearanceError> {
        i.map(|i| {
            self.materials
                .get(i)
                .copied()
                .ok_or(SkpAppearanceError::MissingEntity)
        })
        .transpose()
    }
    fn layer(&self, s: Option<&String>) -> Result<Option<i32>, SkpAppearanceError> {
        s.map(|s| {
            self.tags
                .get(s)
                .copied()
                .ok_or_else(|| SkpAppearanceError::Unsupported(format!("unknown tag {s}")))
        })
        .transpose()
    }
    pub fn apply_face(
        &self,
        s: &SkpFaceAppearance,
        o: &mut FaceOptions,
    ) -> Result<(), SkpAppearanceError> {
        ensure_named_tag(s)?;
        if s.has_uv {
            return Err(SkpAppearanceError::Unsupported(
                "positioned or projected face UV".into(),
            ));
        }
        (o.material, o.back_material, o.layer) = (
            self.paint(s.front)?,
            self.paint(s.back)?,
            self.layer(s.tag.as_ref())?,
        );
        Ok(())
    }
    pub fn apply_placement(
        &self,
        s: &SkpPlacementAppearance,
        o: &mut InstanceOptions,
    ) -> Result<(), SkpAppearanceError> {
        (o.material, o.layer) = (self.paint(s.material)?, self.layer(s.tag.as_ref())?);
        Ok(())
    }
}

// Compare the editable definition graph, not file-local IDs. A native writer
// can legally renumber IDs or rotate a ring start, but changing a shared
// definition, placement, directed boundary, hole or assigned side is loss.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct FaceProof {
    rings: Vec<Vec<[u64; 3]>>,
    front: Option<usize>,
    back: Option<usize>,
    tag: Option<String>,
    hidden: bool,
}
#[derive(PartialEq, Eq)]
struct DefinitionProof {
    is_group: bool,
    faces: Vec<FaceProof>,
    placements: Vec<(
        String,
        String,
        bool,
        Vec<u64>,
        Option<usize>,
        Option<String>,
        bool,
    )>,
}
fn graph_proof(
    raw: &SkpModel,
    geo: &crate::SkpExactImport,
    styles: &SkpAppearanceDocument,
) -> Result<(DefinitionProof, BTreeMap<String, DefinitionProof>), SkpAppearanceError> {
    let bits = |x: f64| if x == 0. { 0 } else { x.to_bits() };
    let build = |r: &Definition,
                 d: &crate::SkpExactDefinition,
                 s: &SkpDefinitionAppearance|
     -> Result<DefinitionProof, SkpAppearanceError> {
        let mut faces = Vec::with_capacity(d.faces.len());
        for (&id, f) in &d.faces {
            let mut rings = Vec::with_capacity(f.loops.len());
            for ring in &f.loops {
                let mut points: Vec<_> = ring
                    .iter()
                    .map(|c| {
                        let edge = &d.edges[&c.edge];
                        d.vertices_in[&edge.vertices[usize::from(!c.forward)]].map(bits)
                    })
                    .collect();
                if let Some((n, _)) = points.iter().enumerate().min_by_key(|(_, p)| *p) {
                    points.rotate_left(n);
                }
                rings.push(points);
            }
            let style = &s.faces[&id];
            faces.push(FaceProof {
                rings,
                front: style.front,
                back: style.back,
                tag: style.tag.clone(),
                hidden: r.faces[&id].hidden,
            });
        }
        faces.sort();
        let mut placements = Vec::with_capacity(s.instances.len());
        for (i, style) in r.instances.iter().zip(&s.instances) {
            let target = &raw.definitions[&style.definition];
            const IDENTITY: [f64; 13] = [1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1.];
            let mat = if i.matrix.is_empty() {
                &IDENTITY[..]
            } else {
                &i.matrix
            };
            placements.push((
                target.name.clone(),
                i.name.clone(),
                i.is_group || target.is_group,
                mat.iter().copied().map(bits).collect(),
                style.material,
                style.tag.clone(),
                i.hidden,
            ));
        }
        Ok(DefinitionProof {
            is_group: r.is_group,
            faces,
            placements,
        })
    };
    let root = build(raw.root(), &geo.root, &styles.root)?;
    let mut defs = BTreeMap::new();
    for (&id, r) in &raw.definitions {
        let p = build(r, &geo.definitions[&id], &styles.definitions[&id])?;
        if defs.insert(r.name.clone(), p).is_some() {
            return Err(SkpAppearanceError::Unsupported(
                "duplicate definition names are not representable by VFF builder".into(),
            ));
        }
    }
    Ok((root, defs))
}

/// Export the architectural **face/placement projection**, not an arbitrary
/// document resave. Preserves local authored face rings, paint and named tags,
/// definition reuse, transforms and placement visibility. File/entity IDs,
/// scenes, style settings, metadata dictionaries and edge display flags are
/// not the output contract. Curves, loose edges, unknown geometric entities,
/// non-lattice rings and unsupported paint are rejected rather than meshed.
pub fn export_skp_face_appearance_vff(
    bytes: &[u8],
    seed: u32,
) -> Result<Vec<u8>, SkpAppearanceError> {
    use crate::{import_skp_exact_model, SkpExactDefinition, SkpImportOptions};
    use openskp::create::{DefinitionOptions, GroupInstanceOptions};
    use openskp::create_vff::{create_vff, DefinitionHandle, VffCreateOptions};
    if !crate::is_skp_bytes(bytes) {
        return Err(SkpAppearanceError::Parse("not an SKP".into()));
    }
    let m = openskp::parse_skp(bytes, &Default::default())
        .map_err(|e| SkpAppearanceError::Parse(e.to_string()))?;
    // Dynamic-component data, typed dictionaries and user annotations are
    // not interchangeable with visual paint. Do not erase them on export.
    let metadata = !m.attribute_dictionaries.is_empty()
        || !m.typed_attribute_dictionaries.is_empty()
        || m.materials.iter().any(|x| {
            !x.attribute_dictionaries.is_empty() || !x.typed_attribute_dictionaries.is_empty()
        })
        || m.layers.iter().any(|x| {
            !x.attribute_dictionaries.is_empty()
                || !x.parsed_dictionaries.is_empty()
                || !x.typed_attribute_dictionaries.is_empty()
        })
        || std::iter::once(m.root())
            .chain(m.definitions.values())
            .any(|d| {
                !d.parsed_dictionaries.is_empty()
                    || !d.typed_attribute_dictionaries.is_empty()
                    || d.faces.values().any(|x| {
                        !x.attribute_dictionaries.is_empty()
                            || !x.typed_attribute_dictionaries.is_empty()
                    })
                    || d.instances.iter().any(|x| {
                        !x.properties.is_empty()
                            || !x.attribute_dictionaries.is_empty()
                            || !x.typed_attribute_dictionaries.is_empty()
                    })
            });
    if metadata {
        return Err(SkpAppearanceError::Unsupported(
            "authored attribute dictionaries are outside the face projection".into(),
        ));
    }
    let g = import_skp_exact_model(
        &m,
        &SkpImportOptions {
            include_hidden_layers: true,
            ..Default::default()
        },
    )
    .map_err(|e| SkpAppearanceError::Parse(e.to_string()))?;
    if let Some(d) = g.diagnostics.first() {
        return Err(SkpAppearanceError::Unsupported(format!(
            "source geometry: {d:?}"
        )));
    }
    let a = skp_appearance_model(&m)?;
    let writer = |e: openskp::create::SkpWriteError| SkpAppearanceError::Writer(e.to_string());
    let mut b = create_vff(VffCreateOptions {
        guid_seed: Some(seed),
        save_time: Some(1),
        definition_time: Some(1),
        ..Default::default()
    })
    .map_err(writer)?;
    let palette = a.write_palette(&mut b)?;
    let faces = |d: &SkpExactDefinition,
                 styles: &SkpDefinitionAppearance,
                 raw: &Definition|
     -> Result<Vec<_>, SkpAppearanceError> {
        let mut used = BTreeSet::new();
        let mut result = Vec::new();
        for &id in d.faces.keys() {
            let rings = crate::exact_face_rings::certify_skp_face_rings(d, id)
                .map_err(|e| SkpAppearanceError::Unsupported(e.to_string()))?;
            let mut positions = |r: &crate::exact_face_rings::SkpCertifiedRing| {
                used.extend(r.coedges.iter().map(|c| c.edge));
                r.vertices
                    .iter()
                    .map(|v| d.vertices_in[v])
                    .collect::<Vec<_>>()
            };
            let points = positions(&rings.outer);
            let mut o = FaceOptions {
                hidden: raw.faces[&id].hidden,
                holes: rings.holes.iter().map(positions).collect(),
                ..Default::default()
            };
            palette.apply_face(&styles.faces[&id], &mut o)?;
            result.push((points, o));
        }
        if used.len() != d.edges.len()
            || d.edges
                .values()
                .flat_map(|e| e.vertices)
                .collect::<BTreeSet<_>>()
                .len()
                != d.vertices_in.len()
        {
            return Err(SkpAppearanceError::Unsupported(format!(
                "loose edges or unused vertices in {}",
                d.name
            )));
        }
        Ok(result)
    };
    let placement = |i: &openskp::model::Instance,
                     s: &SkpPlacementAppearance|
     -> Result<InstanceOptions, SkpAppearanceError> {
        let mut o = InstanceOptions {
            name: Some(i.name.clone()),
            hidden: i.hidden,
            ..Default::default()
        };
        if !i.matrix.is_empty() {
            if i.matrix.len() != 13 || i.matrix[12] != 1.0 {
                return Err(SkpAppearanceError::Unsupported(
                    "non-unit placement homogeneous factor".into(),
                ));
            }
            o.matrix3x3 = i.matrix[..9].try_into().ok();
            o.translation = [i.matrix[9], i.matrix[10], i.matrix[11]];
        }
        palette.apply_placement(s, &mut o)?;
        Ok(o)
    };
    // Emit children first without recursive traversal or occurrence expansion.
    let mut dependents: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let mut deps = BTreeMap::new();
    let mut ready = BTreeSet::new();
    for (&id, d) in &a.definitions {
        let keys: BTreeSet<_> = d.instances.iter().map(|i| i.definition).collect();
        if keys.is_empty() {
            ready.insert(id);
        }
        deps.insert(id, keys.len());
        for k in keys {
            dependents.entry(k).or_default().push(id);
        }
    }
    // The root writer has no add_group_instance(handle). To retain a native
    // root group, emit its definition and placement together in source order.
    // Refuse shared group definitions here rather than converting to components.
    let mut root_groups = BTreeSet::new();
    for (i, s) in m.root().instances.iter().zip(&a.root.instances) {
        if i.is_group || m.definitions[&s.definition].is_group {
            if dependents.contains_key(&s.definition) || !root_groups.insert(s.definition) {
                return Err(SkpAppearanceError::Unsupported(
                    "multiply placed root group".into(),
                ));
            }
        }
    }
    let fill = |id: i64,
                dst: &mut openskp::create_vff::ComponentDefinitionBuilder<'_>,
                closed: &BTreeMap<i64, DefinitionHandle>|
     -> Result<(), SkpAppearanceError> {
        let raw = &m.definitions[&id];
        let d = &g.definitions[&id];
        let s = &a.definitions[&id];
        for (p, o) in faces(d, s, raw)? {
            dst.add_face(&p, &o).map_err(writer)?;
        }
        for (i, s) in raw.instances.iter().zip(&s.instances) {
            let o = placement(i, s)?;
            let handle = closed
                .get(&s.definition)
                .ok_or(SkpAppearanceError::MissingEntity)?;
            if i.is_group || m.definitions[&s.definition].is_group {
                let go = GroupInstanceOptions {
                    name: o.name,
                    hidden: o.hidden,
                    material: o.material,
                    layer: o.layer,
                    matrix3x3: o.matrix3x3,
                    translation: o.translation,
                    ..Default::default()
                };
                dst.add_group_instance(handle, &go).map_err(writer)?;
            } else {
                dst.add_instance(handle, &o).map_err(writer)?;
            }
        }
        Ok(())
    };
    let mut closed: BTreeMap<i64, DefinitionHandle> = BTreeMap::new();
    while let Some(id) = ready.pop_first() {
        if root_groups.contains(&id) {
            continue;
        }
        let d = &g.definitions[&id];

        let mut dst = b
            .add_component_definition(
                &d.name,
                &DefinitionOptions {
                    is_group: d.is_group,
                    ..Default::default()
                },
            )
            .map_err(writer)?;
        fill(id, &mut dst, &closed)?;
        closed.insert(id, dst.close().map_err(writer)?);
        for p in dependents.remove(&id).unwrap_or_default() {
            if let Some(n) = deps.get_mut(&p) {
                *n -= 1;
                if *n == 0 {
                    ready.insert(p);
                }
            }
        }
    }
    if closed.len() + root_groups.len() != a.definitions.len() {
        return Err(SkpAppearanceError::Cycle);
    }
    for (p, o) in faces(&g.root, &a.root, m.root())? {
        b.add_face(&p, &o).map_err(writer)?;
    }
    for (i, s) in m.root().instances.iter().zip(&a.root.instances) {
        if root_groups.contains(&s.definition) {
            let o = placement(i, s)?;
            let mut dst = b
                .add_group(&openskp::create::GroupOptions {
                    name: o.name,
                    hidden: o.hidden,
                    material: o.material,
                    layer: o.layer,
                    matrix3x3: o.matrix3x3,
                    translation: o.translation,
                    ..Default::default()
                })
                .map_err(writer)?;
            fill(s.definition, &mut dst, &closed)?;
            dst.close().map_err(writer)?;
            continue;
        }
        let handle = closed
            .get(&s.definition)
            .ok_or(SkpAppearanceError::MissingEntity)?;
        b.add_instance(handle, &placement(i, s)?).map_err(writer)?;
    }
    let out = b.to_bytes().map_err(writer)?;
    let raw_out = openskp::parse_skp(&out, &Default::default())
        .map_err(|e| SkpAppearanceError::Parse(e.to_string()))?;
    let cold = skp_appearance_model(&raw_out)?;
    let geo_out = import_skp_exact_model(
        &raw_out,
        &SkpImportOptions {
            include_hidden_layers: true,
            ..Default::default()
        },
    )
    .map_err(|e| SkpAppearanceError::Parse(e.to_string()))?;
    if !geo_out.diagnostics.is_empty()
        || graph_proof(&m, &g, &a)? != graph_proof(&raw_out, &geo_out, &cold)?
    {
        return Err(SkpAppearanceError::Unsupported(
            "cold definition/placement, directed face-ring or paint mismatch".into(),
        ));
    }
    // Native VFF may canonicalize opacity or a built-in tag. Neither is
    // evidence that the source palette survived: compare the decoded values.
    let tag_key = |t: &SkpAppearanceTag| (t.name.clone(), t.color, t.hidden, t.line_style.clone());
    let source_tags: BTreeSet<_> = a.tags.iter().map(tag_key).collect();
    let output_tags: BTreeSet<_> = cold.tags.iter().map(tag_key).collect();
    if source_tags != output_tags
        || a.materials != cold.materials
        || a.default_front != cold.default_front
        || a.default_back != cold.default_back
        || a.color_by_tag != cold.color_by_tag
    {
        return Err(SkpAppearanceError::Unsupported(
            "cold palette mismatch (including default tag color/visibility or material alpha)"
                .into(),
        ));
    }
    Ok(out)
}

/// Architectural solid export. Validate every occurrence before writing and
/// re-import the completed bytes into an independent cold solid plan. No
/// output is returned on an open shell, invalid placement or topology loss.
pub fn export_skp_architectural_appearance_vff(
    bytes: &[u8],
    seed: u32,
) -> Result<Vec<u8>, SkpAppearanceError> {
    let opts = crate::SkpImportOptions {
        include_hidden_layers: true,
        ..Default::default()
    };
    let check = |data: &[u8]| {
        crate::prepare_skp_architectural_vff_batch("appearance-audit", data, &opts).map_err(|e| {
            SkpAppearanceError::Unsupported(format!("uncertified architectural solid: {e}"))
        })
    };
    let before = check(bytes)?;
    let out = export_skp_face_appearance_vff(bytes, seed)?;
    let after = check(&out)?;
    if before.bodies.len() != after.bodies.len() {
        return Err(SkpAppearanceError::Unsupported(
            "cold solid count mismatch".into(),
        ));
    }
    Ok(out)
}
