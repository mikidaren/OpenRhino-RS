//! Independent, bounded building IFC inspection. This is not an EXPRESS
//! validator and importer admission is not a proxy for schema validity.
use super::read_spf::{parse_lint_spf, SpfDocument, SpfRow, SpfValue as V};
use super::{
    lint_context::{check_context, LintContext},
    lint_geometry::check_geometry,
    lint_geometry::LintGeometry,
    lint_relations::{check_relations, LintRelations},
    IfcSourceSchema,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Invalid,
    Unverified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LintStatus {
    Verified,
    Unverified,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LintIssue {
    pub severity: Severity,
    pub code: String,
    pub row: Option<usize>,
    pub message: String,
}
#[derive(Debug, Serialize)]
pub struct LintProduct {
    pub row: usize,
    pub guid: Option<String>,
    pub class: String,
    pub name: Option<String>,
    pub level: Option<String>,
    pub level_row: Option<usize>,
    pub geometry: Option<LintGeometry>,
    pub aggregate_members: Vec<usize>,
}
#[derive(Debug, Serialize)]
pub struct LintLevel {
    pub row: usize,
    pub name: Option<String>,
    /// Actual authored optional IfcBuildingStorey.Elevation, converted to SI.
    /// It is not substituted for the geometric placement.
    pub declared_elevation_m: Option<f64>,
    pub world_origin_z_m: Option<f64>,
    pub product_count: usize,
    pub physical_body_count: usize,
    pub bbox_m: Option<[[f64; 3]; 2]>,
}
#[derive(Debug, Serialize)]
pub struct IfcLintReport {
    pub status: LintStatus,
    pub schema: Option<IfcSourceSchema>,
    pub rows: usize,
    pub length_scale_m: Option<f64>,
    pub class_counts: BTreeMap<String, usize>,
    pub level_counts: BTreeMap<usize, usize>,
    pub levels: Vec<LintLevel>,
    pub bbox_m: Option<[[f64; 3]; 2]>,
    pub products: Vec<LintProduct>,
    pub issues: Vec<LintIssue>,
    /// Explicitly different from full EXPRESS validation or import admission.
    pub scope: &'static str,
}
impl IfcLintReport {
    fn empty() -> Self {
        Self { status:LintStatus::Unverified,schema:None,rows:0,length_scale_m:None,
            class_counts:BTreeMap::new(),level_counts:BTreeMap::new(),levels:Vec::new(),bbox_m:None,products:Vec::new(),issues:Vec::new(),
            scope:"bounded building IFC syntax, declared schema, reference graph, placement, units, spatial/element relationships and physical geometry witnesses; not full EXPRESS validation" }
    }
    fn issue(
        &mut self,
        severity: Severity,
        code: &str,
        row: Option<usize>,
        message: impl Into<String>,
    ) {
        self.issues.push(LintIssue {
            severity,
            code: code.into(),
            row,
            message: message.into(),
        });
    }
    fn finish(mut self) -> Self {
        self.issues
            .sort_by(|a, b| (a.row, &a.code, &a.message).cmp(&(b.row, &b.code, &b.message)));
        self.issues.dedup();
        self.status = if self.issues.iter().any(|i| i.severity == Severity::Invalid) {
            LintStatus::Invalid
        } else if self
            .issues
            .iter()
            .any(|i| i.severity == Severity::Unverified)
        {
            LintStatus::Unverified
        } else {
            LintStatus::Verified
        };
        self
    }
}
fn string(v: Option<&V>) -> Option<String> {
    if let Some(V::String(s)) = v {
        Some(s.clone())
    } else {
        None
    }
}
fn reference(v: Option<&V>) -> Option<usize> {
    if let Some(V::Ref(id)) = v {
        Some(*id)
    } else {
        None
    }
}
fn visit_refs(v: &V, refs: &mut Vec<usize>) {
    match v {
        V::Ref(id) => {
            refs.push(*id);
        }
        V::List(a) | V::Typed(_, a) => a.iter().for_each(|x| visit_refs(x, refs)),
        _ => {}
    }
}
fn valid_guid(s: &str) -> bool {
    s.len() == 22
        && matches!(s.as_bytes().first(), Some(b'0'..=b'3'))
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
}
pub(super) fn is_physical_product(row: &SpfRow) -> bool {
    let class = row.keyword.as_str();
    // IFC architectural products can be bodyless assembly parents. Known
    // building classes still count when representation or placement is missing.
    if matches!(
        class,
        "IFCWALL"
            | "IFCWALLSTANDARDCASE"
            | "IFCWALLELEMENTEDCASE"
            | "IFCSLAB"
            | "IFCSLABSTANDARDCASE"
            | "IFCROOF"
            | "IFCBUILDINGELEMENTPROXY"
            | "IFCCOLUMN"
            | "IFCCOLUMNSTANDARDCASE"
            | "IFCBEAM"
            | "IFCBEAMSTANDARDCASE"
            | "IFCCURTAINWALL"
            | "IFCDOOR"
            | "IFCDOORSTANDARDCASE"
            | "IFCWINDOW"
            | "IFCWINDOWSTANDARDCASE"
            | "IFCFOOTING"
            | "IFCSTAIR"
            | "IFCSTAIRFLIGHT"
            | "IFCRAILING"
            | "IFCMEMBER"
            | "IFCMEMBERSTANDARDCASE"
            | "IFCPLATE"
            | "IFCPLATESTANDARDCASE"
            | "IFCBUILDINGELEMENTPART"
            | "IFCOPENINGELEMENT"
            | "IFCOPENINGSTANDARDCASE"
            | "IFCPILE"
            | "IFCRAMP"
            | "IFCRAMPFLIGHT"
            | "IFCCOVERING"
            | "IFCCHIMNEY"
            | "IFCELEMENTASSEMBLY"
            | "IFCFURNISHINGELEMENT"
            | "IFCFURNITURE"
            | "IFCSYSTEMFURNITUREELEMENT"
            | "IFCREINFORCINGBAR"
            | "IFCREINFORCINGMESH"
            | "IFCFASTENER"
            | "IFCMECHANICALFASTENER"
            | "IFCDISCRETEACCESSORY"
    ) {
        return true;
    }
    if matches!(
        class,
        "IFCPROJECT"
            | "IFCSITE"
            | "IFCBUILDING"
            | "IFCBUILDINGSTOREY"
            | "IFCSPACE"
            | "IFCSPATIALZONE"
            | "IFCANNOTATION"
            | "IFCGRID"
            | "IFCVIRTUALELEMENT"
            | "IFCPROXY"
            | "IFCPORT"
            | "IFCDISTRIBUTIONPORT"
            | "IFCSTRUCTURALCURVEMEMBER"
            | "IFCSTRUCTURALSURFACEMEMBER"
            | "IFCSTRUCTURALPOINTCONNECTION"
            | "IFCSTRUCTURALCURVECONNECTION"
            | "IFCSTRUCTURALSURFACECONNECTION"
    ) || class.starts_with("IFCREL")
        || class.ends_with("TYPE")
        || class.ends_with("STYLE")
    {
        return false;
    }
    // At least an actual product-like Root row with a representation slot.
    // The generic shape inspector can return unverified if a class is outside
    // the bounded building witness rather than fabricate a body from an axis.
    row.args.len() >= 7
        && matches!(row.args.first(), Some(V::String(s)) if valid_guid(s))
        && reference(row.args.get(6)).is_some()
}

type ProductWitnesses = (Vec<(LintProduct, bool)>, Vec<LintIssue>);

fn inspect_products(
    doc: &SpfDocument,
    physical: &[usize],
    context: &LintContext,
    rels: &LintRelations,
    angle_factor: Option<f64>,
) -> ProductWitnesses {
    let mut results = Vec::with_capacity(physical.len());
    let mut issues = Vec::new();
    for &id in physical {
        let row = &doc.rows[&id];
        let children = rels.parents.get(&id).cloned().unwrap_or_default();
        let bodyless = matches!(row.args.get(6), None | Some(V::Null)) && !children.is_empty();
        let geometry = if bodyless {
            None
        } else {
            let placement = reference(row.args.get(5));
            let frame = context
                .frames
                .get(&id)
                .or_else(|| placement.and_then(|p| context.frames.get(&p)))
                .copied();
            check_geometry(
                doc,
                id,
                context.length_factor,
                frame,
                &context.contexts,
                angle_factor,
                &mut issues,
            )
        };
        let level = rels
            .storeys
            .get(&id)
            .and_then(|sid| doc.rows.get(sid))
            .and_then(|storey| string(storey.args.get(2)));
        results.push((
            LintProduct {
                row: id,
                guid: string(row.args.first()),
                class: row.keyword.clone(),
                name: string(row.args.get(2)),
                level,
                level_row: rels.storeys.get(&id).copied(),
                geometry,
                aggregate_members: children,
            },
            bodyless,
        ));
    }
    (results, issues)
}

/// Native product witnesses are independent after context/relations have been
/// resolved. Use bounded contiguous chunks, collecting in source-row order
/// so neither report JSON nor diagnostics depends on worker completion order.
/// Browser WASM retains the ordinary single-thread path.
fn inspect_product_batches(
    doc: &SpfDocument,
    physical: &[usize],
    context: &LintContext,
    rels: &LintRelations,
    angle_factor: Option<f64>,
    workers: usize,
) -> Vec<ProductWitnesses> {
    #[cfg(not(target_arch = "wasm32"))]
    if workers > 1 && physical.len() > 1 {
        return std::thread::scope(|scope| {
            let handles: Vec<_> = physical
                .chunks(physical.len().div_ceil(workers))
                .map(|rows| {
                    std::thread::Builder::new()
                        .spawn_scoped(scope, move || {
                            inspect_products(doc, rows, context, rels, angle_factor)
                        })
                        .map_err(|_| rows)
                })
                .collect();
            // Resource-constrained hosts can refuse new OS threads. Process
            // only that failed chunk on the caller instead, in source order.
            // An actual geometry-worker panic is not a recoverable spawn error.
            handles
                .into_iter()
                .map(|batch| match batch {
                    Ok(h) => h.join().expect("IFC lint witness worker panicked"),
                    Err(rows) => inspect_products(doc, rows, context, rels, angle_factor),
                })
                .collect()
        });
    }
    let _ = workers;
    vec![inspect_products(doc, physical, context, rels, angle_factor)]
}

pub fn lint_ifc(source: &str) -> IfcLintReport {
    lint_ifc_with_workers(source, None)
}

fn lint_ifc_with_workers(source: &str, forced_workers: Option<usize>) -> IfcLintReport {
    let mut report = IfcLintReport::empty();
    let doc = match parse_lint_spf(source) {
        Ok(d) => d,
        Err(e) => {
            let severity = if matches!(e, super::Ifc4Error::ResourceLimit) {
                Severity::Unverified
            } else {
                Severity::Invalid
            };
            report.issue(severity, "spf", None, e.to_string());
            return report.finish();
        }
    };
    report.schema = Some(doc.schema);
    report.rows = doc.rows.len();
    // Borrow GUIDs from the parsed source; preserve the previous duplicate
    // owner exactly. Row IDs already arrive uniquely sorted by the document.
    let mut guid_owner = BTreeMap::<&str, usize>::new();
    let mut refs = Vec::new();
    let mut physical = Vec::new();
    for (&id, row) in &doc.rows {
        refs.clear();
        for v in &row.args {
            visit_refs(v, &mut refs);
        }
        refs.sort_unstable();
        refs.dedup();
        for target in &refs {
            if !doc.rows.contains_key(target) {
                report.issue(
                    Severity::Invalid,
                    "missing_reference",
                    Some(id),
                    format!("{} #{} refers to missing #{}", row.keyword, id, target),
                );
            }
        }
        let product = is_physical_product(row);
        if product {
            physical.push(id);
        }
        if product
            || row.keyword.starts_with("IFCREL")
            || matches!(
                row.keyword.as_str(),
                "IFCPROJECT" | "IFCSITE" | "IFCBUILDING" | "IFCBUILDINGSTOREY" | "IFCSPACE"
            )
        {
            if let Some(V::String(guid)) = row
                .args
                .first()
                .filter(|v| matches!(v, V::String(s) if valid_guid(s)))
            {
                if let Some(previous) = guid_owner.insert(guid.as_str(), id) {
                    report.issue(
                        Severity::Invalid,
                        "duplicate_guid",
                        Some(id),
                        format!("GlobalId {guid} is also used by #{previous}"),
                    );
                }
            } else {
                report.issue(
                    Severity::Invalid,
                    "invalid_guid",
                    Some(id),
                    "expected a 22-character IFC GlobalId",
                );
            }
        }
    }
    let context = check_context(&doc, &mut report.issues);
    let angle_factor = super::import_geometry::declared_angle_factor(&doc, None);
    report.length_scale_m = context.length_factor;
    let rels = check_relations(&doc, &mut report.issues);
    let mut bodyless = BTreeSet::new();
    let mut witness = BTreeSet::new();
    #[cfg(not(target_arch = "wasm32"))]
    let workers = forced_workers
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map_or(1, |n| n.get())
                .min(8)
                .min((physical.len() / 512).max(1))
        })
        .clamp(1, 8);
    #[cfg(target_arch = "wasm32")]
    let workers = {
        let _ = forced_workers;
        1
    };
    for (products, issues) in
        inspect_product_batches(&doc, &physical, &context, &rels, angle_factor, workers)
    {
        report.issues.extend(issues);
        for (product, is_bodyless) in products {
            if is_bodyless {
                bodyless.insert(product.row);
            }
            if product.geometry.is_some() {
                witness.insert(product.row);
            }
            *report
                .class_counts
                .entry(product.class.clone())
                .or_default() += 1;
            report.products.push(product);
        }
    }
    // For ordinary separately authored openings, retain the existing
    // independent native subtraction witness. A factorized net wall, however,
    // already represents its material after openings and has a different
    // source contract; use the strict logical verifier rather than cutting
    // material twice or trusting a represented Body's gross quantity.
    let has_invalid = report
        .issues
        .iter()
        .any(|i| i.severity == Severity::Invalid);
    let mut verified_hosts = BTreeSet::new();
    if !rels.openings.is_empty() && !has_invalid {
        let host_keys: BTreeSet<_> = report
            .products
            .iter()
            .filter(|p| rels.openings.contains_key(&p.row) && p.geometry.is_some())
            .filter_map(|p| p.guid.as_ref())
            .map(|guid| format!("{}:{}", doc.schema.identity_namespace(), guid))
            .collect();
        let verified = super::read_ifc_local_file(source)
            .ok()
            .map(|(_, imported, _)| {
                imported
                    .bodies
                    .into_iter()
                    .filter(|body| host_keys.contains(&body.id.0))
                    .filter_map(|body| {
                        let m = tomo_nurbs::brep::v2::measure::measure_with_tolerance(&body, 1e-9)
                            .ok()?;
                        Some((body.id.0, m))
                    })
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        for product in &mut report.products {
            if !rels.openings.contains_key(&product.row) {
                continue;
            }
            let Some(geometry) = &mut product.geometry else {
                continue;
            };
            let key = product
                .guid
                .as_ref()
                .map(|guid| format!("{}:{}", doc.schema.identity_namespace(), guid));
            if let Some(m) = key
                .as_ref()
                .and_then(|key| verified.get(key))
                .filter(|m| m.volume.is_finite() && m.volume > 0.)
            {
                geometry.volume_m3 = m.volume;
                geometry.bbox_m = [
                    [m.bounds.min.x, m.bounds.min.y, m.bounds.min.z],
                    [m.bounds.max.x, m.bounds.max.y, m.bounds.max.z],
                ];
                geometry.volume_basis = "native_material_after_openings";
                geometry.bbox_basis = "native_analytic";
                verified_hosts.insert(product.row);
            }
        }
    }
    // Mapped multipart products need a native logical witness. An already
    // cut single-part logical wall may instead use the source writer's
    // direct Body plus authored placement chain, with no IFCMAPPEDITEM row.
    // In both cases the same strict native factorized reader either proves
    // the material and explicit relationships or leaves it unverified.
    let mapped = doc.rows.values().any(|r| r.keyword == "IFCMAPPEDITEM");
    let needs_factorized = !has_invalid
        && doc.schema == IfcSourceSchema::Ifc4
        && ((mapped
            && report.issues.iter().any(|i| {
                i.severity == Severity::Unverified
                    && matches!(
                        i.code.as_str(),
                        "body_geometry_unverified" | "body_measure_unverified"
                    )
            }))
            || rels
                .openings
                .keys()
                .any(|row| !verified_hosts.contains(row)));
    if needs_factorized {
        match super::import::read_factorized_lint_geometry(source) {
            Ok(mut native) => {
                let mut replaced = BTreeSet::new();
                for product in &mut report.products {
                    let Some(guid) = product.guid.as_ref() else {
                        continue;
                    };
                    let Some(geometry) = native.remove(guid) else {
                        continue;
                    };
                    let host = rels.openings.contains_key(&product.row);
                    if host && geometry.volume_basis != "native_material_after_openings" {
                        continue;
                    }
                    if host {
                        verified_hosts.insert(product.row);
                    }
                    product.geometry = Some(geometry);
                    witness.insert(product.row);
                    replaced.insert(product.row);
                }
                report.issues.retain(|issue| {
                    !(issue.severity == Severity::Unverified
                        && issue.row.is_some_and(|row| replaced.contains(&row))
                        && matches!(
                            issue.code.as_str(),
                            "body_geometry_unverified" | "body_measure_unverified"
                        ))
                });
            }
            // These are independently proved native logical violations, not
            // merely an unsupported factorized import profile.
            Err(super::Ifc4Error::Invalid(reason))
                if mapped
                    && matches!(
                        reason,
                        "duplicate mapped representation item"
                            | "actual logical opening placement does not belong to its wall host"
                            | "actual opening has direct spatial containment"
                            | "actual logical filling placement or relationship invalid"
                            | "actual filling and its wall host have different spatial containment"
                            | "actual cutter outside rectangular host envelope"
                            | "actual filling part outside rough opening"
                            | "actual logical filling group is empty"
                            | "actual host or cutter has positive material overlap"
                            | "actual opening rectangular topology invalid"
                            | "actual rectangular body volume differs from corner envelope"
                            | "actual native material volume differs from occupied host cells"
                    ) =>
            {
                report.issue(Severity::Invalid, "factorized_native_invalid", None, reason)
            }
            _ => {}
        }
    }
    if !has_invalid {
        for product in &report.products {
            if rels.openings.contains_key(&product.row) && !verified_hosts.contains(&product.row) {
                report.issues.push(LintIssue{severity:Severity::Unverified,code:"net_opening_volume".into(),row:Some(product.row),
                    message:"Body is closed; the net material after separately related openings is not independently witnessed".into()});
            }
        }
    }
    let mut bounds: Option<[[f64; 3]; 2]> = None;
    for p in &report.products {
        if matches!(
            p.class.as_str(),
            "IFCOPENINGELEMENT" | "IFCOPENINGSTANDARDCASE"
        ) {
            continue;
        }
        if let Some(level) = p.level_row {
            *report.level_counts.entry(level).or_default() += 1;
        }
        if let Some(g) = &p.geometry {
            if let Some(b) = bounds.as_mut() {
                for axis in 0..3 {
                    b[0][axis] = b[0][axis].min(g.bbox_m[0][axis]);
                    b[1][axis] = b[1][axis].max(g.bbox_m[1][axis]);
                }
            } else {
                bounds = Some(g.bbox_m);
            }
        }
    }
    report.bbox_m = bounds;
    let mut levels: BTreeMap<usize, LintLevel> = doc
        .rows
        .iter()
        .filter(|(_, r)| r.keyword == "IFCBUILDINGSTOREY")
        .map(|(&id, row)| {
            let elevation = match row.args.get(9) {
                Some(V::Real(v)) => Some(*v),
                Some(V::Integer(v)) => Some(*v as f64),
                _ => None,
            }
            .and_then(|v| context.length_factor.map(|u| v * u))
            .filter(|v| v.is_finite());
            (
                id,
                LintLevel {
                    row: id,
                    name: string(row.args.get(2)),
                    declared_elevation_m: elevation,
                    world_origin_z_m: context.frames.get(&id).map(|f| f.origin.z),
                    product_count: *report.level_counts.get(&id).unwrap_or(&0),
                    physical_body_count: 0,
                    bbox_m: None,
                },
            )
        })
        .collect();
    for product in &report.products {
        if matches!(
            product.class.as_str(),
            "IFCOPENINGELEMENT" | "IFCOPENINGSTANDARDCASE"
        ) {
            continue;
        }
        if let (Some(level), Some(g)) = (
            product.level_row.and_then(|id| levels.get_mut(&id)),
            &product.geometry,
        ) {
            level.physical_body_count += g.native_part_count.unwrap_or(1);
            if let Some(bounds) = level.bbox_m.as_mut() {
                for axis in 0..3 {
                    bounds[0][axis] = bounds[0][axis].min(g.bbox_m[0][axis]);
                    bounds[1][axis] = bounds[1][axis].max(g.bbox_m[1][axis]);
                }
            } else {
                level.bbox_m = Some(g.bbox_m);
            }
        }
    }
    report.levels = levels.into_values().collect();
    // A bodyless assembly must actually resolve to geometric leaves, not a
    // rel-only shell. Propagate witnesses in reverse dependency order, linear
    // in graph size; a cycle can never self-certify.
    let mut reverse = BTreeMap::<usize, Vec<usize>>::new();
    let mut remaining = BTreeMap::<usize, usize>::new();
    for &parent in &bodyless {
        let children = rels.parents.get(&parent).map(Vec::as_slice).unwrap_or(&[]);
        let unique: BTreeSet<_> = children.iter().copied().collect();
        remaining.insert(parent, unique.len());
        for child in unique {
            reverse.entry(child).or_default().push(parent);
        }
    }
    let mut ready: Vec<_> = witness.iter().copied().collect();
    while let Some(child) = ready.pop() {
        if let Some(parents) = reverse.get(&child) {
            for parent in parents {
                if let Some(n) = remaining.get_mut(parent) {
                    *n -= 1;
                    if *n == 0 && witness.insert(*parent) {
                        ready.push(*parent);
                    }
                }
            }
        }
    }
    for id in bodyless.difference(&witness) {
        report.issue(Severity::Unverified,"assembly_geometry",Some(*id),"bodyless parent does not resolve to a complete set of independently witnessed geometric children");
    }
    if report.products.is_empty() {
        report.issue(
            Severity::Unverified,
            "no_physical_products",
            None,
            "no building physical product geometry was witnessed",
        );
    }
    report.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parallel_native_product_witnesses_preserve_complete_ordered_report() {
        let independent = include_str!("fixtures/h1-independent-two-products.ifc");
        let openings = include_str!("fixtures/g4-native-cardinal-doorway.ifc");
        let malformed = independent.replace(
            "IFCEXTRUDEDAREASOLID(#80,#84,#85,2.)",
            "IFCEXTRUDEDAREASOLID(#80,#84,#85,0.)",
        );
        assert_ne!(malformed, independent);
        for (source, expected_products) in
            [(independent, 2), (openings, 1), (malformed.as_str(), 2)]
        {
            let serial = lint_ifc_with_workers(source, Some(1));
            let parallel = lint_ifc_with_workers(source, Some(4));
            // Every emitted field including exact float formatting and issue
            // order is compared; the CLI uses this same report for JSON.
            assert_eq!(format!("{serial:?}"), format!("{parallel:?}"));
            // Opening relations are not independent physical products.
            assert_eq!(serial.products.len(), expected_products);
            if source == malformed {
                assert_eq!(serial.status, LintStatus::Invalid);
            } else {
                assert!(!serial
                    .issues
                    .iter()
                    .any(|i| i.severity == Severity::Invalid));
            }
        }
    }

    #[test]
    fn declared_schema_and_dangling_owner_are_reported_without_import_admission() {
        let source =
            include_str!("../../../tomo-cli/tests/fixtures/generic-legacy-two-walls-openings.ifc");
        // Replace only an existing data-row reference with an unbound id.
        let row = source
            .lines()
            .find(|l| l.contains("=IFCRELVOIDSELEMENT("))
            .unwrap();
        let replacement = format!("{}#999999);", row.rsplit_once('#').unwrap().0);
        let broken = source.replacen(row, &replacement, 1);
        let report = lint_ifc(&broken);
        assert_eq!(report.schema, Some(IfcSourceSchema::Ifc2x3));
        assert_eq!(report.status, LintStatus::Invalid);
        assert!(report.issues.iter().any(|i| i.code == "missing_reference"
            && i.message.contains("#999999")
            && i.row.is_some()));
    }
}
