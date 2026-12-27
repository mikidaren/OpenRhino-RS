//! Project a validated session document into real OpenNURBS table records.
//! Uses the native archive's table rows and object attribute references;
//! definition ownership and occurrences are never expanded or flattened.
use super::write_container::ChunkWriter;
use super::write_geometry::encode_geometry_with_source_curve;
use super::write_spline_hints::{self, ArchivePoles};
use super::{
    document_metadata, native_natural_sheet, unsupported, KernelEntityV2, KernelSessionV2,
    Native3dmGeometry, Surface3D, R, UUID_LAYER,
};
use super::{Curve3D, Native3dmSourceCurveHints};
use crate::brep::v2::session_document::{
    native_document_unit_factor, DocumentDefinitionV2, DocumentGeometryV2, DocumentGraphV2,
    DocumentIdV2, DocumentInstanceV2, DocumentLayerV2, DocumentMaterialSourceV2,
    DocumentMaterialV2, DocumentObjectModeV2, DocumentOwnerV2,
};
use std::collections::{BTreeMap, BTreeSet};

const T_MATERIAL: u32 = 0x10000010;
const T_LAYER: u32 = 0x10000011;
const T_OBJECT: u32 = 0x10000013;
const T_GROUP: u32 = 0x10000018;
const T_DEFINITION: u32 = 0x10000021;
const ANON: u32 = 0x40008000;
const NIL: [u8; 16] = [0; 16];
// OpenNURBS class identities in archive GUID byte order.
const MATERIAL: [u8; 16] = [
    188, 219, 181, 96, 96, 230, 211, 17, 191, 228, 0, 16, 131, 1, 34, 240,
];
const GROUP: [u8; 16] = [
    151, 159, 29, 114, 69, 54, 196, 68, 139, 230, 178, 207, 105, 125, 37, 206,
];
const DEFINITION: [u8; 16] = [
    246, 191, 248, 38, 24, 38, 127, 65, 161, 88, 21, 61, 100, 169, 73, 137,
];

const MAX_STRING_UNITS: usize = 65_535; // Terminator is counted separately.

#[derive(Clone, Copy)]
enum Payload<'a> {
    Entity(&'a KernelEntityV2),
    Occurrence(&'a DocumentInstanceV2),
}

struct ObjectRecord<'a> {
    id: &'a DocumentIdV2,
    archive: [u8; 16],
    name: &'a str,
    layer: i32,
    material: Option<i32>,
    source: DocumentMaterialSourceV2,
    mode: DocumentObjectModeV2,
    groups: Vec<i32>,
    payload: Payload<'a>,
}

pub(super) struct DocumentPlan<'a> {
    graph: &'a DocumentGraphV2,
    archive_version:u32,
    materials: BTreeMap<&'a DocumentIdV2, i32>,
    records: Vec<ObjectRecord<'a>>,
    order: Vec<usize>,
    source_curves: Option<&'a Native3dmSourceCurveHints>,
}

/// Raw 3DM references use little endian for the first three GUID fields.
/// Canonical UUID text must actually identify the pre-existing session body;
/// this exporter never fixes an inconsistent handle by changing the UUID.
pub(super) fn uuid(id: &DocumentIdV2) -> R<[u8; 16]> {
    let hex = |b: u8| match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        _ => Err(unsupported("noncanonical document UUID")),
    };
    let text = id.0.as_bytes();
    if text.len() != 36 || [8, 13, 18, 23].iter().any(|&i| text[i] != b'-') {
        return Err(unsupported("noncanonical document UUID"));
    }
    let mut bytes = [0; 16];
    let mut j = 0;
    for out in &mut bytes {
        if [8, 13, 18, 23].contains(&j) {
            j += 1;
        }
        *out = (hex(text[j])? << 4) | hex(text[j + 1])?;
        j += 2;
    }
    if bytes == NIL {
        return Err(unsupported("nil document UUID"));
    }
    bytes[..4].reverse();
    bytes[4..6].reverse();
    bytes[6..8].reverse();
    Ok(bytes)
}
pub(super) fn entity_text(id: [u8; 16]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut value = String::with_capacity(32);
    for b in id {
        value.push(char::from(HEX[(b >> 4) as usize]));
        value.push(char::from(HEX[(b & 15) as usize]));
    }
    value
}
fn ix(i: usize) -> R<i32> {
    i32::try_from(i).map_err(|_| unsupported("native table index overflow"))
}
fn count(i: usize) -> R<u32> {
    u32::try_from(i).map_err(|_| unsupported("native table count overflow"))
}
fn lookup(map: &BTreeMap<&DocumentIdV2, i32>, id: &DocumentIdV2) -> R<i32> {
    map.get(id)
        .copied()
        .ok_or_else(|| unsupported("missing native table reference"))
}
fn table_indices<'a>(
    ids: impl Iterator<Item = &'a DocumentIdV2>,
) -> R<BTreeMap<&'a DocumentIdV2, i32>> {
    ids.enumerate().map(|(i, id)| Ok((id, ix(i)?))).collect()
}
fn text(s: &str) -> R<()> {
    if s.contains('\0') || s.encode_utf16().count() > MAX_STRING_UNITS {
        return Err(unsupported(
            "text cannot be represented by the admitted native UTF-16 field",
        ));
    }
    Ok(())
}
fn name(s: &str, empty_ok: bool) -> R<()> {
    text(s)?;
    if s.is_empty() && empty_ok {
        return Ok(());
    }
    let Some(first) = s.chars().next() else {
        return Err(unsupported("unnamed native component"));
    };
    if first.is_whitespace()
        || matches!(first, '(' | ')' | '[' | ']' | '{' | '}')
        || s.trim() != s
        || s.chars().any(char::is_control)
    {
        return Err(unsupported(
            "native component name would require normalization",
        ));
    }
    Ok(())
}
fn raw_i(w: &mut ChunkWriter<'_>, i: i32) -> R<()> {
    w.raw(&i.to_le_bytes())
}
fn raw_u(w: &mut ChunkWriter<'_>, i: u32) -> R<()> {
    w.raw(&i.to_le_bytes())
}
fn scalar(w: &mut ChunkWriter<'_>, x: f64) -> R<()> {
    if !x.is_finite() {
        return Err(unsupported("non-finite native metadata scalar"));
    }
    w.raw(&x.to_le_bytes())
}
fn bit(w: &mut ChunkWriter<'_>, b: bool) -> R<()> {
    w.raw(&[u8::from(b)])
}
fn version(w: &mut ChunkWriter<'_>) -> R<()> {
    raw_u(w, 1)?;
    raw_u(w, 0)
}
fn string(w: &mut ChunkWriter<'_>, s: &str) -> R<()> {
    text(s)?;
    if s.is_empty() {
        return raw_u(w, 0);
    }
    raw_u(w, count(s.encode_utf16().count() + 1)?)?;
    for z in s.encode_utf16().chain([0]) {
        w.raw(&z.to_le_bytes())?;
    }
    Ok(())
}
fn empty_bounds(w: &mut ChunkWriter<'_>) -> R<()> {
    // ON_BoundingBox EmptyBoundingBox (min.x > max.x). It is the same
    // deliberately invalid cache used for static blocks and references in an
    // independently authored archive, not a computed geometry textbox.
    for x in [1., 0., 0., -1., 0., 0.] {
        scalar(w, x)?;
    }
    Ok(())
}

fn can_drop_empty_table(code: u32, payload: u64) -> bool {
    // A standard absent-content table framing is exactly its 12-byte
    // end-marker. A plugin user table cannot be inferred empty this way.
    payload == 12
        && matches!(
            code,
            0x10000012
                | 0x10000014
                | 0x10000016
                | 0x10000019
                | 0x10000020
                | 0x10000022
                | 0x10000023
                | 0x10000024
                | 0x10000025
                | 0x10000026
        )
}
fn definition_units(d: &DocumentDefinitionV2) -> R<()> {
    let ok = match d.units {
        0 => d.metres_per_unit.to_bits() == 1_f64.to_bits() && d.custom_unit_name.is_empty(),
        11 => {
            d.metres_per_unit.is_normal()
                && d.metres_per_unit > 0.
                && !d.custom_unit_name.is_empty()
        }
        u => {
            native_document_unit_factor(u)
                .is_some_and(|f| f.to_bits() == d.metres_per_unit.to_bits())
                && d.custom_unit_name.is_empty()
        }
    };
    if !ok {
        return Err(unsupported(
            "unsupported or inconsistent static definition units",
        ));
    }
    text(&d.custom_unit_name)
}

/// Require a genuine graph session. In particular do not silently omit a
/// new root entity that has never been assigned document layer attributes.
pub(super) fn prepare(session: &KernelSessionV2) -> R<DocumentPlan<'_>> {
    let graph = session
        .document_graph()
        .ok_or_else(|| unsupported("no native-compatible document graph"))?;
    let n = graph.objects.len().saturating_add(graph.instances.len());
    if !(1..=super::MAX_DOCUMENT_OBJECT_RECORDS).contains(&n) || graph.layers.is_empty() {
        return Err(unsupported(
            "native object table outside strict writer budget",
        ));
    }
    if graph
        .source_omissions
        .iter()
        .any(|o| !can_drop_empty_table(o.type_code, o.byte_length))
    {
        return Err(unsupported(
            "source document has opaque, unrepresented native table data",
        ));
    }
    if !native_document_unit_factor(graph.unit_system)
        .is_some_and(|f| f.to_bits() == graph.metres_per_unit.to_bits())
    {
        return Err(unsupported("invalid document length unit metadata"));
    }
    let layers = table_indices(graph.layers.iter().map(|r| &r.id))?;
    let materials = table_indices(graph.materials.iter().map(|r| &r.id))?;

    let mut layer_names = BTreeSet::new();
    for (ordinal, layer) in graph.layers.iter().enumerate() {
        name(&layer.name, false)?;
        // Native McNeel readers load layers in table order and can drop a
        // forward parent UUID (independently reproduced on V7 and V8).
        // Preserve authored order; never silently reorder or flatten.
        if let Some(parent) = &layer.parent {
            if lookup(&layers, parent)? >= ix(ordinal)? {
                return Err(unsupported(
                    "native 3DM requires parent layer before child; explicitly reorder layers",
                ));
            }
        }
        if layer.name.contains("::")
            || !layer_names.insert((layer.parent.as_ref(), layer.name.to_lowercase()))
        {
            return Err(unsupported(
                "duplicate or qualified native sibling layer name",
            ));
        }
    }
    for m in &graph.materials {
        name(&m.name, true)?;
        if m.plugin_id.is_some() || m.render_material_id.is_some() {
            return Err(unsupported(
                "external material plugin or render material cannot be reproduced",
            ));
        }
    }
    let mut definition_names = BTreeSet::new();
    for d in &graph.definitions {
        name(&d.name, false)?;
        if d.members.is_empty() || !definition_names.insert(d.name.to_lowercase()) {
            return Err(unsupported(
                "empty or ambiguously named native block definition",
            ));
        }
        definition_units(d)?;
        text(&d.description)?;
        text(&d.url)?;
        text(&d.url_tag)?;
    }
    // ON_Group records contain identity/name/index only; membership is
    // encoded on geometry/instance object attributes. A document group
    // containing another group has no equivalent standard object record.
    // In particular, flattening would lose the authored hierarchy and
    // subsequent Ungroup behavior. Refuse before planning native records.
    let group_ids: BTreeSet<_> = graph.groups.iter().map(|g| &g.id).collect();
    if graph
        .groups
        .iter()
        .any(|g| g.members.iter().any(|id| group_ids.contains(id)))
    {
        return Err(unsupported(
            "nested document groups have no exact native 3DM group-to-group representation",
        ));
    }
    let mut group_names = BTreeSet::new();
    for g in &graph.groups {
        name(&g.name, false)?;
        if !group_names.insert(g.name.to_lowercase()) {
            return Err(unsupported("ambiguous native group name"));
        }
    }

    let mut records = Vec::with_capacity(n);
    let mut roots = BTreeSet::new();
    for r in &graph.objects {
        let entity = match (&r.owner, &r.geometry) {
            (DocumentOwnerV2::Model, DocumentGeometryV2::SessionEntity { id }) => {
                if !roots.insert(id) {
                    return Err(unsupported("duplicate model geometry binding"));
                }
                session
                    .entity(id)
                    .ok_or_else(|| unsupported("model object has no live session geometry"))?
            }
            (
                DocumentOwnerV2::Definition { .. },
                DocumentGeometryV2::DefinitionEntity { entity },
            ) => entity,
            _ => {
                return Err(unsupported(
                    "definition geometry ownership cannot be flattened",
                ))
            }
        };
        let archive = uuid(&r.id)?;
        if entity.id().0 != entity_text(archive) && !matches!(&r.owner,DocumentOwnerV2::Model) {
            return Err(unsupported(
                "native UUID would change the existing geometry handle",
            ));
        }
        name(&r.name, true)?;
        records.push(ObjectRecord {
            id: &r.id,
            archive,
            name: &r.name,
            layer: lookup(&layers, &r.layer)?,
            material: r
                .material
                .as_ref()
                .map(|id| lookup(&materials, id))
                .transpose()?,
            source: r.material_source,
            mode: r.mode,
            groups: Vec::new(),
            payload: Payload::Entity(entity),
        });
    }
    if session
        .entities()
        .map(|(id, _)| id)
        .collect::<BTreeSet<_>>()
        != roots
    {
        return Err(unsupported(
            "session contains extra entities without document attributes",
        ));
    }
    for a in &graph.instances {
        name(&a.name, true)?;
        records.push(ObjectRecord {
            id: &a.id,
            archive: uuid(&a.id)?,
            name: &a.name,
            layer: lookup(&layers, &a.layer)?,
            material: a
                .material
                .as_ref()
                .map(|id| lookup(&materials, id))
                .transpose()?,
            source: a.material_source,
            mode: a.mode,
            groups: Vec::new(),
            payload: Payload::Occurrence(a),
        });
    }
    let order = order_records(graph, &mut records)?;
    Ok(DocumentPlan {
        archive_version:80,
        graph,
        materials,
        records,
        order,
        source_curves: None,
    })
}

/// ON_Group stores no independent member list/order. A reader obtains that
/// ordering from the objects that carry group membership attributes. Preserve
/// all graph order constraints with one bounded deterministic object-table
/// order; contradictory group constraints are not silently normalized.
fn order_records(graph: &DocumentGraphV2, records: &mut [ObjectRecord<'_>]) -> R<Vec<usize>> {
    let index: BTreeMap<_, _> = records.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    if index.len() != records.len() {
        return Err(unsupported("duplicate native object identifier"));
    }
    let mut next = vec![BTreeSet::new(); records.len()];
    let mut incoming = vec![0usize; records.len()];
    let mut edge = |a: usize, b: usize| {
        if next[a].insert(b) {
            incoming[b] += 1;
        }
    };
    for (a, b) in (0..graph.objects.len()).zip(1..graph.objects.len()) {
        edge(a, b);
    }
    for (a, b) in (graph.objects.len()..records.len()).zip(graph.objects.len() + 1..records.len()) {
        edge(a, b);
    }
    for (i, group) in graph.groups.iter().enumerate() {
        let mut prev = None;
        for id in &group.members {
            let at = index
                .get(id)
                .copied()
                .ok_or_else(|| unsupported("group has no native object record"))?;
            records[at].groups.push(ix(i)?);
            if let Some(p) = prev {
                edge(p, at);
            }
            prev = Some(at);
        }
    }
    let mut ready: BTreeSet<_> = incoming
        .iter()
        .enumerate()
        .filter_map(|(i, &n)| (n == 0).then_some(i))
        .collect();
    let mut order = Vec::with_capacity(records.len());
    while let Some(a) = ready.pop_first() {
        order.push(a);
        for &b in &next[a] {
            incoming[b] -= 1;
            if incoming[b] == 0 {
                ready.insert(b);
            }
        }
    }
    if order.len() != records.len() {
        return Err(unsupported(
            "group member orders cannot coexist in one native object table",
        ));
    }
    Ok(order)
}

fn layer_record(
    w: &mut ChunkWriter<'_>,
    i: i32,
    layer: &DocumentLayerV2,
    material: Option<i32>,
) -> R<()> {
    w.long(0x20008050, |record| {
        record.class(UUID_LAYER, |data| {
            data.raw(&[0x1f])?;
            raw_i(
                data,
                if layer.visible {
                    0
                } else if layer.locked {
                    2
                } else {
                    1
                },
            )?;
            raw_i(data, i)?;
            raw_i(data, -1)?; // default IGES level
            raw_i(data, material.unwrap_or(-1))?;
            raw_i(data, 0)?; // obsolete interoperable model index
            data.raw(&layer.color)?;
            data.raw(&[0; 4])?; // obsolete default short pattern/pattern index
            scalar(data, 0.)?;
            scalar(data, 1.)?;
            string(data, &layer.name)?;
            bit(data, layer.visible)?;
            raw_i(data, -1)?; // by default no explicit line pattern
            data.raw(&layer.plot_color)?;
            scalar(data, layer.plot_weight_mm)?;
            bit(data, layer.locked)?;
            data.raw(&uuid(&layer.id)?)?;
            data.raw(&layer.parent.as_ref().map(uuid).transpose()?.unwrap_or(NIL))?;
            bit(data, layer.expanded)?;
            data.long(ANON, |rendering| {
                version(rendering)?;
                raw_u(rendering, 0)
            })?;
            data.raw(&NIL)?; // no display material replacement
            data.raw(&[0]) // end optional layer fields
        })
    })
}

fn material_record(w: &mut ChunkWriter<'_>, i: i32, m: &DocumentMaterialV2) -> R<()> {
    if m.plugin_id.is_some() || m.render_material_id.is_some() {
        return Err(unsupported("external material cannot be reproduced"));
    }
    w.long(0x20008040, |record| {
        record.class(MATERIAL, |payload| {
            payload.long(ANON, |d| {
                version(d)?;
                d.long(ANON, |c| {
                    version(c)?;
                    raw_u(c, if m.name.is_empty() { 5 } else { 13 })?;
                    c.raw(&uuid(&m.id)?)?;
                    raw_i(c, i)?;
                    if !m.name.is_empty() {
                        string(c, &m.name)?;
                    }
                    Ok(())
                })?;
                d.raw(&NIL)?; // no external plug-in provenance
                for color in [
                    m.ambient,
                    m.diffuse,
                    m.emission,
                    m.specular,
                    m.reflection,
                    m.transparent,
                ] {
                    d.raw(&color)?;
                }
                for x in [m.ior, m.reflectivity, m.shine, m.transparency] {
                    scalar(d, x)?;
                }
                d.long(ANON, |textures| {
                    version(textures)?;
                    raw_u(textures, 0)
                })?;
                raw_u(d, 0)?; // no material channel mappings
                for f in [m.shareable, m.disable_lighting, m.fresnel] {
                    bit(d, f)?;
                }
                for x in [
                    m.reflection_glossiness,
                    m.refraction_glossiness,
                    m.fresnel_ior,
                ] {
                    scalar(d, x)?;
                }
                d.raw(&NIL)?;
                bit(d, m.use_texture_alpha)
            })
        })
    })
}

fn definition_record(w: &mut ChunkWriter<'_>, i: i32, b: &DocumentDefinitionV2) -> R<()> {
    definition_units(b)?;
    w.long(0x20008076, |record| {
        record.class(DEFINITION, |payload| {
            payload.long(ANON, |d| {
                version(d)?;
                d.long(0x40008002, |identity| {
                    version(identity)?;
                    identity.raw(&[0, 1])?;
                    identity.raw(&uuid(&b.id)?)?;
                    identity.raw(&[0, 1])?;
                    raw_i(identity, i)?;
                    identity.raw(&[1])?;
                    string(identity, &b.name)
                })?;
                raw_u(d, 1)?; // static embedded definition
                d.long(ANON, |units| {
                    version(units)?;
                    raw_u(units, b.units)?;
                    scalar(units, b.metres_per_unit)?;
                    string(units, &b.custom_unit_name)
                })?;
                for s in [&b.description, &b.url, &b.url_tag] {
                    string(d, s)?;
                }
                empty_bounds(d)?;
                bit(d, true)?; // geometry member IDs follow
                raw_u(d, count(b.members.len())?)?;
                for id in &b.members {
                    d.raw(&uuid(id)?)?;
                }
                bit(d, false) // no external source dependency
            })
        })
    })
}

fn attribute(w: &mut ChunkWriter<'_>, r: &ObjectRecord<'_>) -> R<()> {
    w.long(0x02008072, |a| {
        a.raw(&[0x2e])?;
        a.raw(&r.archive)?;
        raw_i(a, r.layer)?;
        if !r.name.is_empty() {
            a.raw(&[1])?;
            string(a, r.name)?;
        }
        if let Some(i) = r.material {
            a.raw(&[4])?;
            raw_i(a, i)?;
        }
        let mode = match r.mode {
            DocumentObjectModeV2::Normal => 0,
            DocumentObjectModeV2::Hidden => 1,
            DocumentObjectModeV2::Locked => 2,
            DocumentObjectModeV2::DefinitionMember => 3,
        };
        if mode != 0 {
            a.raw(&[12, mode])?;
        }
        let source = match r.source {
            DocumentMaterialSourceV2::Layer => 0,
            DocumentMaterialSourceV2::Object => 1,
            DocumentMaterialSourceV2::Parent => 3,
        };
        if source != 0 {
            a.raw(&[16, source])?;
        }
        if !r.groups.is_empty() {
            a.raw(&[18])?;
            raw_u(a, count(r.groups.len())?)?;
            for &g in &r.groups {
                raw_i(a, g)?;
            }
        }
        a.raw(&[0]) // end attribute tags
    })
}

fn occurrence(w: &mut ChunkWriter<'_>, r: &DocumentInstanceV2) -> R<()> {
    w.class(document_metadata::INSTANCE, |data| {
        data.raw(&[0x10])?;
        data.raw(&uuid(&r.definition)?)?;
        for row in r.native_transform {
            for x in row {
                scalar(data, x)?;
            }
        }
        empty_bounds(data)
    })
}

fn object(
    w: &mut ChunkWriter<'_>,
    r: &ObjectRecord<'_>,
    units: u32,
    source: Option<&ArchivePoles>,
    archive_version:u32,
) -> R<()> {
    w.long(0x20008070, |record| {
        let mut identity=None;
        match r.payload {
            Payload::Occurrence(a) => {
                record.short(0x82000071,4096)?;
                occurrence(record,a)?;
            }
            Payload::Entity(e) => {
                // Natural-sheet session import synthesizes only this exact
                // rectangle; never project arbitrary B-Rep faces to sheets.
                let geometry=match e {
                    KernelEntityV2::Point{point,..}=>Native3dmGeometry::Point(*point),
                    KernelEntityV2::Curve{curve,..}=>Native3dmGeometry::Curve(curve.clone()),
                    KernelEntityV2::Body{body}=>{
                        let exact_sheet=if matches!(body.shells.as_slice(),[s] if s.kind==crate::brep::v2::ShellKind::Open){
                            match body.faces.as_slice(){
                                [f]=>match &f.surface {
                                    Surface3D::NurbsSurface{surface} if native_natural_sheet(body.id.clone(),surface).is_ok_and(|b|b==*body)=>Some(surface),
                                    _=>None,
                                },
                                _=>None,
                            }
                        }else{None};
                        match exact_sheet{
                            Some(s)=>Native3dmGeometry::Surface(Surface3D::NurbsSurface{surface:s.clone()}),
                            None=>Native3dmGeometry::Body(body.clone()),
                        }
                    }
                };
                let hint_body=match e{
                    KernelEntityV2::Body{body} if r.mode!=DocumentObjectModeV2::DefinitionMember &&
                        (e.id().0!=entity_text(r.archive) ||
                        (matches!(&geometry,Native3dmGeometry::Body(_))&&super::authored_identity::requires_root_identity(body,r.archive)))=>Some(body),
                    _=>None,
                };
                let geometry=match hint_body{
                    Some(b)=>Native3dmGeometry::Body(super::authored_identity::to_world(b)?),
                    None=>geometry,
                };
                let encoded=match source {
                    Some(poles) => encode_geometry_with_source_curve(&geometry, units, poles)?,
                    None => super::write_geometry::encode_geometry_engineering(&geometry, units, hint_body.is_some()||e.id().0!=entity_text(r.archive))?,
                };
                if let Some(b)=hint_body{
                    identity=Some((super::authored_identity::KEY,super::authored_identity::Identity::new(b,r.archive,units,encoded.class_record.as_bytes())?.json()?));
                }else if e.id().0!=entity_text(r.archive){
                    identity=Some((super::authored_identity::ENTITY_KEY,super::authored_identity::EntityIdentity::encode(&e.id().0,r.archive,units,encoded.class_record.as_bytes())?));
                }
                record.short(0x82000071,encoded.object_type)?;
                record.child(&encoded.class_record)?;
            }
        }
        attribute(record,r)?;
        if let Some((key,value))=identity{super::standard_user_strings::write_identity(record,key,&value,archive_version)?;}
        record.short(0x8200007f,0)
    })
}

impl<'a> DocumentPlan<'a> {
    pub(super) fn with_source_curves(
        mut self,
        source: Option<&'a Native3dmSourceCurveHints>,
    ) -> Self {
        self.source_curves = source;
        self
    }

    fn source_curve(&self, r: &ObjectRecord<'_>) -> Option<&ArchivePoles> {
        match r.payload {
            Payload::Entity(KernelEntityV2::Curve {
                curve: Curve3D::NurbsCurve { curve },
                ..
            }) if r.mode != DocumentObjectModeV2::DefinitionMember => {
                self.source_curves?
                    .matching(r.archive, self.graph.unit_system, curve)
            }
            _ => None,
        }
    }

    pub(super) fn verify_source_curves(&self, bytes: &[u8]) -> R<()> {
        if self.source_curves.is_none() {
            return Ok(());
        }
        let expected = self
            .records
            .iter()
            .filter_map(|row| self.source_curve(row).map(|poles| (row.archive, poles)))
            .collect();
        write_spline_hints::verify_written(bytes, expected)
    }
    pub(super) fn set_archive_version(&mut self,version:u32){self.archive_version=version;}
    pub(super) fn unit_system(&self) -> u32 {
        self.graph.unit_system
    }

    /// Write table records only. Archive table framing and TABLE_END are
    /// owned by the container; callers must emit these with real table order.
    pub(super) fn emit_table(&self, tag: u32, w: &mut ChunkWriter<'_>) -> R<()> {
        match tag {
            T_MATERIAL => {
                for (i, m) in self.graph.materials.iter().enumerate() {
                    material_record(w, ix(i)?, m)?;
                }
            }
            T_LAYER => {
                for (i, l) in self.graph.layers.iter().enumerate() {
                    let m = l
                        .material
                        .as_ref()
                        .map(|x| lookup(&self.materials, x))
                        .transpose()?;
                    layer_record(w, ix(i)?, l, m)?;
                }
            }
            T_GROUP => {
                for (i, g) in self.graph.groups.iter().enumerate() {
                    w.long(0x20008073, |record| {
                        record.class(GROUP, |d| {
                            d.raw(&[0x11])?;
                            raw_i(d, ix(i)?)?;
                            string(d, &g.name)?;
                            d.raw(&uuid(&g.id)?)
                        })
                    })?;
                }
            }
            T_DEFINITION => {
                for (i, d) in self.graph.definitions.iter().enumerate() {
                    definition_record(w, ix(i)?, d)?;
                }
            }
            T_OBJECT => {
                for &i in &self.order {
                    let row = &self.records[i];
                    object(w, row, self.graph.unit_system, self.source_curve(row),self.archive_version)?;
                }
            }
            _ => return Err(unsupported("not a writable native document table")),
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "write_document_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "l1_document_exchange_tests.rs"]
mod l1_document_exchange_tests;
