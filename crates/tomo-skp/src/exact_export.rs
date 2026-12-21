//! Native VFF exact face-loop exchange for the same bounded convex profile
//! admitted by the exact source importer. This is not a mesh export path.
use crate::{
    import_skp_exact_bytes, prepare_skp_exact_batch, promote_skp_exact_convex_planar, SkpError,
    SkpImportOptions, SkpPreparedBatch, METRES_PER_INCH,
};
use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
use openskp::create_vff::{check_integrity, create_vff, VffCreateOptions};
use openskp::zip::{ZipArchive, ZipFileStat};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    validate::validate, BodyId, BrepBodyV2, Curve3D, Orientation, ShellKind, Surface3D,
};

const VALIDATION_TOLERANCE: f64 = 1e-9;
type Point = [u64; 3];
type Polygon = Vec<Point>;

fn refused(error: impl std::fmt::Display) -> SkpError {
    SkpError::WriteFailed(format!("exact SKP VFF export refused: {error}"))
}

fn inches(m: f64) -> Result<f64, SkpError> {
    let inch = m / METRES_PER_INCH;
    if !inch.is_finite() || inch * METRES_PER_INCH != m {
        return Err(refused(
            "coordinate is not exactly reversible through native inches",
        ));
    }
    Ok(if inch == 0. { 0. } else { inch })
}

fn local_inches(p: Vec3) -> Result<[f64; 3], SkpError> {
    fn coordinate(m: f64) -> Result<f64, SkpError> {
        // Inverse division need not round back to precisely the authored
        // lattice point (e.g. 6 inches times the binary64 SI factor).
        // Select the nearest bounded lattice candidate, then require exact
        // forward multiplication equality. No tolerance/rounding admission.
        let q = (m / METRES_PER_INCH * 4096.).round();
        let inch = q / 4096.;
        if !q.is_finite() || q.abs() > (1 << 24) as f64 || inch * METRES_PER_INCH != m {
            return Err(refused(
                "local coordinate is outside the bounded exact 1/4096-inch lattice",
            ));
        }
        Ok(if inch == 0. { 0. } else { inch })
    }
    Ok([coordinate(p.x)?, coordinate(p.y)?, coordinate(p.z)?])
}

fn key(p: [f64; 3]) -> Point {
    p.map(|x| if x == 0. { 0. } else { x }.to_bits())
}

/// Native writer and reader can reorder face rows and rotate a loop's start
/// corner. Compare the directed cyclic boundary itself, never a vertex cloud.
fn loop_key(mut row: Polygon) -> Polygon {
    if let Some((i, _)) = row.iter().enumerate().min_by_key(|(_, p)| *p) {
        row.rotate_left(i);
    }
    row
}

fn edge_key(a: Point, b: Point) -> [Point; 2] {
    if a <= b {
        [a, b]
    } else {
        [b, a]
    }
}

/// Export exactly one definition-local, closed, strictly convex planar B-Rep
/// as a native VFF 2021+ SKP component and one proper cardinal occurrence.
/// Both local coordinates and occurrence translation must round-trip to/from
/// SketchUp inches without rounding the original metric numbers; local
/// coordinates must satisfy the importer's bounded dyadic lattice proof.
///
/// The actual writer bytes are independently decoded by the source importer,
/// certified as a closed convex shell, and compared against all local
/// vertices, undirected edges, directed cyclic faces, and the original pose.
/// This path has no triangulation, repair, shape-specific fixture, or fallback.
/// It preserves geometry/topology rather than TOMO IDs: SKP allocates fresh
/// source IDs, whose associations are exposed by the exact importer. Scene
/// graph, layers, materials, nonplanar/concave/open/holed geometry, and
/// noncardinal placements are outside this body's export contract.
pub fn export_skp_exact_body(body: &BrepBodyV2) -> Result<Vec<u8>, SkpError> {
    if body.shells.len() != 1
        || body.shells[0].kind != ShellKind::Outer
        || body.coedges.iter().any(|c| c.twin.is_none())
    {
        return Err(refused("requires one closed outer shell"));
    }
    if !(4..=128).contains(&body.vertices.len())
        || !(6..=378).contains(&body.edges.len())
        || !(4..=252).contains(&body.faces.len())
        || body.loops.len() != body.faces.len()
        || body.coedges.len() != body.edges.len() * 2
    {
        return Err(refused("topology exceeds the bounded convex profile"));
    }
    validate(body, VALIDATION_TOLERANCE).map_err(refused)?;

    let mut vertices = BTreeMap::new();
    let mut expected_vertices = BTreeSet::new();
    for v in &body.vertices {
        let p = local_inches(v.position)?;
        if !expected_vertices.insert(key(p)) {
            return Err(refused("duplicate vertex position"));
        }
        vertices.insert(&v.id, p);
    }
    let mut expected_edges = BTreeSet::new();
    let mut edges = BTreeMap::new();
    for e in &body.edges {
        let Curve3D::Line { start, end } = &e.curve else {
            return Err(refused("analytic or NURBS edge would need approximation"));
        };
        let (a, b) = (vertices[&e.start], vertices[&e.end]);
        // Validation may permit tolerance-sewing: refuse any actual discrepancy
        // in a line endpoint, rather than silently replacing its geometry.
        if local_inches(*start)? != a
            || local_inches(*end)? != b
            || e.domain.min != 0.
            || e.domain.max != 1.
        {
            return Err(refused(
                "line does not exactly match its master endpoints and unit domain",
            ));
        }
        if !expected_edges.insert(edge_key(key(a), key(b))) {
            return Err(refused("duplicate geometric edge"));
        }
        edges.insert(&e.id, e);
    }
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let mut polygons = Vec::new();
    let mut expected_faces = BTreeSet::new();
    for face in &body.faces {
        if !matches!(face.surface, Surface3D::Plane { .. }) || !face.inner_loops.is_empty() {
            return Err(refused(
                "planar simple faces only; curve/hole approximation forbidden",
            ));
        }
        let boundary = loops[face
            .outer_loop
            .as_ref()
            .ok_or_else(|| refused("missing outer loop"))?];
        if !(3..=128).contains(&boundary.coedges.len()) {
            return Err(refused("face outside bounded polygon size"));
        }
        let mut points = Vec::new();
        for id in &boundary.coedges {
            let c = coedges[id];
            let e = edges[&c.edge];
            let vertex = if c.orientation == Orientation::Forward {
                &e.start
            } else {
                &e.end
            };
            points.push(vertices[vertex]);
        }
        // Coedge order already traverses the oriented face; reversing it
        // would turn an Orientation::Reversed surface inward.
        if !expected_faces.insert(loop_key(points.iter().copied().map(key).collect())) {
            return Err(refused("duplicate directed face"));
        }
        polygons.push(points);
    }

    let f = body.placement.frame();
    let rotation = [
        f.x_axis.x, f.y_axis.x, f.normal.x, f.x_axis.y, f.y_axis.y, f.normal.y, f.x_axis.z,
        f.y_axis.z, f.normal.z,
    ];
    let signed_axis = |v: [f64; 3]| {
        v.iter().filter(|x| **x == 0.).count() == 2 && v.iter().any(|x| x.abs() == 1.)
    };
    if ![f.x_axis, f.y_axis, f.normal]
        .into_iter()
        .all(|p| signed_axis([p.x, p.y, p.z]))
        || f.x_axis.cross(f.y_axis) != f.normal
    {
        return Err(refused("only proper cardinal placement is supported"));
    }
    let translation = [
        inches(f.origin.x)?,
        inches(f.origin.y)?,
        inches(f.origin.z)?,
    ];

    let mut writer = create_vff(VffCreateOptions::default()).map_err(refused)?;
    let mut definition = writer
        .add_component_definition("TOMO3D exact solid", &DefinitionOptions::default())
        .map_err(refused)?;
    for face in polygons {
        definition
            .add_face(&face, &FaceOptions::default())
            .map_err(refused)?;
    }
    let handle = definition.close().map_err(refused)?;
    writer
        .add_instance(
            &handle,
            &InstanceOptions {
                translation,
                matrix3x3: Some(rotation),
                ..Default::default()
            },
        )
        .map_err(refused)?;
    let bytes = writer.to_bytes().map_err(refused)?;
    if !check_integrity(&bytes).map_err(refused)? {
        return Err(refused("native VFF integrity check failed"));
    }
    let options = SkpImportOptions::default();
    let doc = import_skp_exact_bytes(&bytes, &options).map_err(refused)?;
    let [instance] = doc.root.instances.as_slice() else {
        return Err(refused("cold read did not produce one occurrence"));
    };
    if !doc.diagnostics.is_empty()
        || !doc.root.vertices_in.is_empty()
        || !doc.root.edges.is_empty()
        || !doc.root.faces.is_empty()
        || doc.definitions.len() != 1
    {
        return Err(refused(
            "cold read contains unexpected source entities or diagnostics",
        ));
    }
    if instance.proper_cardinal_placement().map_err(refused)? != body.placement {
        return Err(refused("cold read changed occurrence placement"));
    }
    let native = doc
        .definitions
        .get(&instance.definition)
        .ok_or_else(|| refused("cold read missing component definition"))?;
    let promoted = promote_skp_exact_convex_planar(
        native,
        BodyId("verify-native-export".into()),
        VALIDATION_TOLERANCE,
    )
    .map_err(refused)?;
    if (
        promoted.vertices.len(),
        promoted.edges.len(),
        promoted.faces.len(),
    ) != (body.vertices.len(), body.edges.len(), body.faces.len())
    {
        return Err(refused("cold read differs in topology cardinality"));
    }
    let native_vertices: BTreeSet<_> = native.vertices_in.values().copied().map(key).collect();
    let native_edges: BTreeSet<_> = native
        .edges
        .values()
        .map(|e| {
            edge_key(
                key(native.vertices_in[&e.vertices[0]]),
                key(native.vertices_in[&e.vertices[1]]),
            )
        })
        .collect();
    let native_faces: BTreeSet<_> = native
        .faces
        .values()
        .map(|face| {
            loop_key(
                face.loops[0]
                    .iter()
                    .map(|c| {
                        let e = native.edges[&c.edge];
                        key(native.vertices_in[&e.vertices[if c.forward { 0 } else { 1 }]])
                    })
                    .collect(),
            )
        })
        .collect();
    if native_vertices != expected_vertices
        || native_edges != expected_edges
        || native_faces != expected_faces
    {
        return Err(refused(
            "native writer changed an exact vertex, edge, or directed face loop",
        ));
    }
    // Exercise the exact occurrence/batch promotion too, not only local
    // definition geometry. This refuses nonrepresentable world composition.
    let batch =
        prepare_skp_exact_batch("verify-native-export", &bytes, &options).map_err(refused)?;
    if batch.bodies.len() != 1 || batch.bodies[0].placement != body.placement {
        return Err(refused(
            "cold exact batch changed body cardinality or placement",
        ));
    }
    Ok(bytes)
}

#[derive(PartialEq, Eq)]
struct ArchiveMember {
    name: Vec<u8>,
    compressed: u64,
    expanded: u64,
    checksum: u32,
    method: u16,
    flags: u16,
}

impl ArchiveMember {
    fn agrees_with(&self, central: &ZipFileStat) -> bool {
        self.name == central.filename
            && self.compressed == central.comp_size
            && self.expanded == central.uncomp_size
            && self.checksum == central.crc32
            && self.method == central.method
            && self.flags == central.bit_flag
    }
}

// Bound ordinary local ZIP member declarations before invoking the VFF
// decoder. The exact workflow accepts the native 2025-style local-size
// records emitted by the existing writer; descriptor/extended-size records
// are not admitted rather than letting a small file expand without a bound.
fn check_native_archive_budget(bytes: &[u8]) -> Result<(), SkpError> {
    let invalid =
        || SkpError::InvalidSkp("invalid or unsupported native VFF archive framing".into());
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(SkpError::BudgetExceeded(
            "exact VFF file exceeds 16 MiB".into(),
        ));
    }
    let marker = crate::native_vff_marker_offset(bytes).ok_or_else(invalid)?;
    let zip_start = marker.checked_add(13).ok_or_else(invalid)?;
    let mut pos = zip_start;
    let mut expanded = 0usize;
    let mut count = 0usize;
    let mut local = BTreeMap::new();
    let mut names = BTreeSet::new();
    while bytes.get(pos..pos + 4) == Some(b"PK\x03\x04") {
        let h = bytes.get(pos..pos + 30).ok_or_else(invalid)?;
        let flags = u16::from_le_bytes([h[6], h[7]]);
        if flags & 8 != 0 {
            return Err(invalid());
        }
        let compressed = u32::from_le_bytes(h[18..22].try_into().unwrap()) as usize;
        let plain = u32::from_le_bytes(h[22..26].try_into().unwrap()) as usize;
        let name = u16::from_le_bytes([h[26], h[27]]) as usize;
        let extra = u16::from_le_bytes([h[28], h[29]]) as usize;
        count += 1;
        expanded = expanded
            .checked_add(plain)
            .filter(|n| *n <= 64 * 1024 * 1024)
            .ok_or_else(|| {
                SkpError::BudgetExceeded("exact VFF declared expanded size exceeds 64 MiB".into())
            })?;
        if count > 1024 {
            return Err(SkpError::BudgetExceeded(
                "exact VFF archive exceeds 1024 members".into(),
            ));
        }
        let filename_start = pos.checked_add(30).ok_or_else(invalid)?;
        let filename_end = filename_start.checked_add(name).ok_or_else(invalid)?;
        let filename = bytes
            .get(filename_start..filename_end)
            .ok_or_else(invalid)?;
        // The existing decoder uses case-insensitive names and bounded C
        // string filenames. Do not admit ambiguous or truncated member names.
        if filename.is_empty()
            || filename.len() > 511
            || filename.contains(&0)
            || !names.insert(filename.to_ascii_lowercase())
        {
            return Err(invalid());
        }
        local.insert(
            (pos - zip_start) as u64,
            ArchiveMember {
                name: filename.to_vec(),
                compressed: compressed as u64,
                expanded: plain as u64,
                checksum: u32::from_le_bytes(h[14..18].try_into().unwrap()),
                method: u16::from_le_bytes(h[8..10].try_into().unwrap()),
                flags,
            },
        );
        pos = pos
            .checked_add(30)
            .and_then(|n| n.checked_add(name))
            .and_then(|n| n.checked_add(extra))
            .and_then(|n| n.checked_add(compressed))
            .filter(|n| *n <= bytes.len())
            .ok_or_else(invalid)?;
    }
    if count == 0 || bytes.get(pos..pos + 4) != Some(b"PK\x01\x02") {
        return Err(invalid());
    }
    // The existing decoder reads the central directory. Prove that every
    // central member has exactly one already-budgeted local declaration and
    // identical metadata before either integrity check or decompression.
    let archive =
        ZipArchive::new(bytes.get(zip_start..).ok_or_else(invalid)?).map_err(|_| invalid())?;
    if archive.len() != local.len() {
        return Err(invalid());
    }
    for index in 0..archive.len() {
        let central = archive.stat(index as u32).map_err(|_| invalid())?;
        let row = local
            .remove(&central.local_header_ofs)
            .ok_or_else(invalid)?;
        if !row.agrees_with(&central) {
            return Err(invalid());
        }
    }
    if !local.is_empty() {
        return Err(invalid());
    }
    Ok(())
}

/// Strict native VFF-only batch admission for the recognized source geometry
/// exposed by the existing OpenSKP decoder. No classic-MFC fallback or returned
/// source diagnostic can be silently hidden by a successful bounded promotion.
/// Does not attest unknown native records outside that decoder's recognized
/// geometry inventory, nor appearance or editing metadata.
pub fn prepare_skp_exact_vff_batch(
    namespace: &str,
    bytes: &[u8],
    opts: &SkpImportOptions,
) -> Result<SkpPreparedBatch, SkpError> {
    prepare_skp_exact_vff_batch_with_profile(namespace, bytes, opts, false)
}

/// Read-only inspection of the recognised, budget-checked native VFF source.
/// Reported omissions are not a certificate that unrecognized records are absent.
pub fn inspect_skp_exact_vff(
    bytes: &[u8],
    opts: &SkpImportOptions,
) -> Result<crate::SkpExactImport, SkpError> {
    let invalid = |message: String| SkpError::InvalidSkp(message);
    check_native_archive_budget(bytes)?;
    if !check_integrity(bytes).map_err(|e| invalid(e.to_string()))? {
        return Err(invalid("native VFF integrity check failed".into()));
    }
    import_skp_exact_bytes(bytes, opts)
}

/// An explicit opt-in admits exact cardinal reflection of complete closed
/// planar components. The default remains strict proper-only.
pub fn prepare_skp_exact_vff_batch_with_profile(
    namespace: &str,
    bytes: &[u8],
    opts: &SkpImportOptions,
    allow_cardinal_reflection: bool,
) -> Result<SkpPreparedBatch, SkpError> {
    let invalid = |message: String| SkpError::InvalidSkp(message);
    let doc = inspect_skp_exact_vff(bytes, opts)?;
    if !doc.diagnostics.is_empty()
        || !doc.root.complete_source_geometry
        || doc
            .definitions
            .values()
            .any(|d| !d.complete_source_geometry)
    {
        return Err(invalid(format!(
            "exact VFF source has omissions or {} diagnostics (first: {:?})",
            doc.diagnostics.len(),
            doc.diagnostics.first()
        )));
    }
    crate::exact_import::prepare_skp_exact_batch_from_doc(
        namespace,
        &doc,
        opts,
        allow_cardinal_reflection,
    )
    .map_err(|e| invalid(e.to_string()))
}

#[cfg(test)]
mod archive_metadata_tests {
    use super::*;

    #[test]
    fn native_member_reconciliation_refuses_inconsistent_checksum_metadata() {
        // A benign metadata unit test with no crafted archive or payload.
        let local = ArchiveMember {
            name: b"ordinary-record".to_vec(),
            compressed: 16,
            expanded: 16,
            checksum: 42,
            method: 0,
            flags: 0,
        };
        let mut central = ZipFileStat {
            index: 0,
            filename: local.name.clone(),
            comp_size: local.compressed,
            uncomp_size: local.expanded,
            crc32: local.checksum,
            method: local.method,
            bit_flag: local.flags,
            local_header_ofs: 0,
            external_attr: 0,
            is_directory: false,
        };
        assert!(local.agrees_with(&central));
        central.crc32 += 1;
        assert!(!local.agrees_with(&central));
    }
}
