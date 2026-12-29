//! Independent IFC exchange checks for SI length scale, architectural
//! containment and local-placement link integrity. No native decoder policy
//! is involved: the IFC spatial and placement graphs are distinct.
use super::lint::{LintIssue, Severity};
use super::read_spf::{SpfDocument, SpfValue as V};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};

fn report(issues: &mut Vec<LintIssue>, severity: Severity, code: &str, row: Option<usize>, message: &str) {
    issues.push(LintIssue {
        severity,
        code: code.into(),
        row,
        message: message.into(),
    });
}
fn invalid(issues: &mut Vec<LintIssue>, code: &str, row: Option<usize>, message: &str) {
    report(issues, Severity::Invalid, code, row, message)
}
fn unverified(issues: &mut Vec<LintIssue>, code: &str, row: Option<usize>, message: &str) {
    report(issues, Severity::Unverified, code, row, message)
}
fn rf(v: Option<&V>) -> Option<usize> {
    match v { Some(V::Ref(id)) => Some(*id), _ => None }
}
fn en(v: Option<&V>) -> Option<&str> {
    match v { Some(V::Enum(s)) => Some(s.trim_matches('.')), _ => None }
}
fn list(v: Option<&V>) -> Option<&[V]> {
    match v { Some(V::List(l)) => Some(l), _ => None }
}
fn prefix(v: Option<&V>) -> Option<f64> {
    match v {
        Some(V::Null) => Some(1.),
        Some(V::Enum(s)) => Some(match s.trim_matches('.') {
            "EXA" => 1e18, "PETA" => 1e15, "TERA" => 1e12,
            "GIGA" => 1e9, "MEGA" => 1e6, "KILO" => 1e3,
            "HECTO" => 1e2, "DECA" => 1e1, "DECI" => 1e-1,
            "CENTI" => 1e-2, "MILLI" => 1e-3, "MICRO" => 1e-6,
            "NANO" => 1e-9, "PICO" => 1e-12, "FEMTO" => 1e-15,
            "ATTO" => 1e-18, _ => return None,
        }),
        _ => None,
    }
}
fn check_units(d: &SpfDocument, project: usize, issues: &mut Vec<LintIssue>) -> Option<f64> {
    let p = d.rows.get(&project)?;
    let Some(assignment) = rf(p.args.get(8)) else {
        invalid(issues, "missing_units", Some(project), "IfcProject has no required unit assignment");
        return None;
    };
    let Some(row) = d.rows.get(&assignment).filter(|r| r.keyword == "IFCUNITASSIGNMENT") else {
        invalid(issues, "invalid_units", Some(assignment), "IfcProject unit assignment must reference IfcUnitAssignment");
        return None;
    };
    let Some(units) = list(row.args.first()).filter(|v| !v.is_empty()) else {
        invalid(issues, "invalid_units", Some(assignment), "IfcUnitAssignment has no units");
        return None;
    };
    let mut length_seen = false;
    let mut scale = None;
    for v in units {
        let Some(unit_id) = rf(Some(v)) else {
            invalid(issues, "invalid_unit_reference", Some(assignment), "unit assignment member is not an entity reference");
            continue;
        };
        let Some(unit) = d.rows.get(&unit_id) else {
            invalid(issues, "invalid_unit_reference", Some(unit_id), "assigned unit does not exist");
            continue;
        };
        if en(unit.args.get(1)) != Some("LENGTHUNIT") {
            continue;
        }
        if length_seen {
            invalid(issues, "duplicate_length_unit", Some(unit_id), "multiple length units create an ambiguous geometry scale");
            scale = None;
            continue;
        }
        length_seen = true;
        match unit.keyword.as_str() {
            "IFCSIUNIT" => {
                if en(unit.args.get(3)) == Some("METRE") && matches!(unit.args.first(), Some(V::Derived)) {
                    scale = prefix(unit.args.get(2));
                }
                if scale.is_none() {
                    invalid(issues, "invalid_length_unit", Some(unit_id), "invalid IFC SI metre or SI prefix declaration");
                }
            }
            "IFCCONVERSIONBASEDUNIT" | "IFCCONVERSIONBASEDUNITWITHOFFSET" | "IFCCONTEXTDEPENDENTUNIT" => {
                unverified(issues, "unverified_length_unit", Some(unit_id), "non-SI length unit is declared; physical scale is not certified by this lint profile");
            }
            _ => invalid(issues, "invalid_length_unit", Some(unit_id), "length unit declaration has an incompatible entity type"),
        }
    }
    if !length_seen {
        invalid(issues, "missing_length_unit", Some(assignment), "unit assignment has no length unit");
    }
    scale
}

fn spatial_rank(k: &str) -> Option<usize> {
    match k {
        "IFCPROJECT" => Some(0),
        "IFCSITE" => Some(1),
        "IFCBUILDING" => Some(2),
        "IFCBUILDINGSTOREY" => Some(3),
        _ => None,
    }
}
fn check_spatial(d: &SpfDocument, project: usize, issues: &mut Vec<LintIssue>) {
    let nodes: BTreeMap<_, _> = d.rows.iter()
        .filter_map(|(&id, r)| spatial_rank(&r.keyword).map(|rank| (id, rank)))
        .collect();
    let mut parent = BTreeMap::new();
    for (&id, row) in &d.rows {
        if row.keyword != "IFCRELAGGREGATES" {
            continue;
        }
        let Some(members) = list(row.args.get(5)) else {
            invalid(issues, "invalid_spatial_aggregation", Some(id), "IfcRelAggregates must have a child entity set");
            continue;
        };
        for child in members {
            let Some(child_id) = rf(Some(child)) else { continue };
            let Some(&rank) = nodes.get(&child_id) else { continue };
            let Some(parent_id) = rf(row.args.get(4)) else {
                invalid(issues, "missing_spatial_parent", Some(child_id), "spatial node has no aggregation parent");
                continue;
            };
            let Some(&parent_rank) = nodes.get(&parent_id) else {
                invalid(issues, "invalid_spatial_parent", Some(child_id), "spatial aggregate parent is not a spatial hierarchy node");
                continue;
            };
            // Strict rank progression also proves no cycles can occur in
            // valid Site → Building → Storey hierarchy edges.
            if rank == 0 || parent_rank.checked_add(1) != Some(rank) {
                invalid(issues, "invalid_spatial_parent", Some(child_id), "expected Project → Site → Building → Storey hierarchy (no reversed or cyclic edges)");
            }
            if parent.insert(child_id, parent_id).is_some() {
                invalid(issues, "duplicate_spatial_parent", Some(child_id), "spatial node belongs to multiple aggregates");
            }
        }
    }
    for (rank, label) in [(1, "IfcSite"), (2, "IfcBuilding"), (3, "IfcBuildingStorey")] {
        if !nodes.values().any(|&r| r == rank) {
            invalid(issues, "incomplete_spatial_tree", Some(project), &format!("required architectural spatial tree lacks {label}"));
        }
    }
    for (&id, &rank) in &nodes {
        if rank == 0 { continue; }
        if !parent.contains_key(&id) {
            invalid(issues, "missing_spatial_parent", Some(id), "spatial node has no parent in the project hierarchy");
        }
    }
}
fn scalar(v: &V) -> Option<f64> {
    match v {
        V::Real(n) if n.is_finite() => Some(*n),
        V::Integer(n) if n.unsigned_abs() <= (1u64 << 53) => Some(*n as f64),
        _ => None,
    }
}
fn vector(d: &SpfDocument, reference: Option<&V>, keyword: &str, dimension: usize) -> Option<Vec3> {
    let row = d.rows.get(&rf(reference)?)?;
    if row.keyword != keyword { return None; }
    match list(row.args.first())? {
        [x,y] if dimension == 2 => Some(Vec3::new(scalar(x)?, scalar(y)?, 0.)),
        [x,y,z] if dimension == 3 => Some(Vec3::new(scalar(x)?,scalar(y)?,scalar(z)?)),
        _ => None,
    }
}
fn normal(v: Vec3) -> Option<Vec3> {
    let a = v.x.abs().max(v.y.abs()).max(v.z.abs());
    if !a.is_finite() || a == 0. { return None; }
    let v = Vec3::new(v.x / a, v.y / a, v.z / a);
    Some(v * (1. / v.length()))
}
fn rigid_frame(origin: Vec3, normal_axis: Vec3, x: Vec3) -> Option<Plane> {
    if ![origin.x,origin.y,origin.z].into_iter().all(f64::is_finite) { return None; }
    let normal_axis = normal(normal_axis)?;
    let y_axis = normal(normal_axis.cross(normal(x)?))?;
    let x_axis = normal(y_axis.cross(normal_axis))?;
    Some(Plane { origin, x_axis, y_axis, normal: normal_axis })
}
fn axis_frame(d: &SpfDocument, id: usize, factor: f64) -> Option<Plane> {
    let row = d.rows.get(&id)?;
    let dimension = match row.keyword.as_str() { "IFCAXIS2PLACEMENT2D" => 2, "IFCAXIS2PLACEMENT3D" => 3, _ => return None };
    let origin = vector(d, row.args.first(), "IFCCARTESIANPOINT", dimension)? * factor;
    let (z, reference) = match (row.keyword.as_str(), row.args.as_slice()) {
        ("IFCAXIS2PLACEMENT2D", [_,x]) => (
            Vec3::unit_z(), if matches!(x,V::Null) { Vec3::unit_x() } else {
                let v = vector(d, Some(x), "IFCDIRECTION", 2)?;
                if v.z != 0. { return None; } v
            }),
        ("IFCAXIS2PLACEMENT3D", [_,z,x]) => {
            let z = if matches!(z,V::Null) { Vec3::unit_z() } else { normal(vector(d,Some(z),"IFCDIRECTION",3)?)? };
            let x = if matches!(x,V::Null) {
                if z.cross(Vec3::unit_x()).length() == 0. { Vec3::unit_y() } else { Vec3::unit_x() }
            } else { vector(d,Some(x),"IFCDIRECTION",3)? };
            (z,x)
        }
        _ => return None,
    };
    rigid_frame(origin,z,reference)
}
fn compose(parent: Plane, local: Plane) -> Option<Plane> {
    let direction = |v: Vec3| parent.x_axis*v.x + parent.y_axis*v.y + parent.normal*v.z;
    rigid_frame(parent.origin + direction(local.origin), direction(local.normal), direction(local.x_axis))
}
fn model_contexts(d: &SpfDocument, project: usize, issues: &mut Vec<LintIssue>, factor: Option<f64>) -> (BTreeSet<usize>, Option<Plane>) {
    let mut contexts = BTreeSet::new();
    let mut base: Option<Plane> = None;
    let mut conflicting = false;
    let Some(p) = d.rows.get(&project) else { return (contexts,base) };
    let Some(root_refs) = list(p.args.get(7)) else {
        invalid(issues,"missing_model_context",Some(project),"project has no representation contexts");
        return (contexts,base);
    };
    for root in root_refs {
        let Some(id) = rf(Some(root)) else { continue; };
        let Some(r) = d.rows.get(&id).filter(|r| r.keyword=="IFCGEOMETRICREPRESENTATIONCONTEXT") else {
            invalid(issues,"invalid_model_context",Some(id),"project representation context is missing or invalid");
            continue;
        };
        if r.args.get(2).and_then(scalar) != Some(3.) { continue; }
        let Some(axis) = rf(r.args.get(4)) else {
            invalid(issues,"invalid_context_placement",Some(id),"3D representation context lacks WorldCoordinateSystem");
            continue;
        };
        let Some(frame) = axis_frame(d,axis,factor.unwrap_or(1.)) else {
            invalid(issues,"invalid_context_placement",Some(id),"invalid 3D representation context WorldCoordinateSystem");
            continue;
        };
        contexts.insert(id);
        if let Some(prev) = base {
            if prev != frame { conflicting = true; }
        } else { base = Some(frame); }
    }
    if contexts.is_empty() {
        invalid(issues,"missing_model_context",Some(project),"project has no 3D representation context");
    }
    let roots = contexts.clone();
    for (&id,r) in &d.rows {
        if r.keyword == "IFCGEOMETRICREPRESENTATIONSUBCONTEXT" {
            if let Some(parent) = rf(r.args.get(6)) {
                if roots.contains(&parent) && r.args.len()==10 && r.args[2..6].iter().all(|v| matches!(v,V::Derived)) {
                    contexts.insert(id);
                } else if roots.contains(&parent) {
                    invalid(issues,"invalid_subcontext",Some(id),"subcontext overrides inherited placement or dimension");
                }
            }
        }
    }
    if conflicting {
        unverified(issues,"unverified_context_transform",Some(project),"several Model contexts have different world frames; one absolute transform is not inferred");
        base = None;
    }
    (contexts, if factor.is_some() { base } else { None })
}

fn check_placements(d: &SpfDocument, issues: &mut Vec<LintIssue>, factor: Option<f64>, base: Option<Plane>) -> BTreeMap<usize,Plane> {
    let mut edges = BTreeMap::<usize, Option<usize>>::new();
    let mut locals = BTreeMap::new();
    for (&id, row) in &d.rows {
        if row.keyword != "IFCLOCALPLACEMENT" { continue; }
        let valid_parent_encoding = matches!(row.args.first(), Some(V::Null | V::Ref(_)));
        let parent = match row.args.first() {
            Some(V::Null) => None,
            Some(V::Ref(p)) => {
                match d.rows.get(p).map(|r| r.keyword.as_str()) {
                    Some("IFCLOCALPLACEMENT") => {}
                    Some("IFCGRIDPLACEMENT" | "IFCLINEARPLACEMENT") => {
                        unverified(issues, "unverified_placement_parent", Some(id), "local placement has an unsupported non-local placement parent");
                    }
                    _ => invalid(issues, "invalid_placement_parent", Some(id), "local placement parent is missing or not an IfcObjectPlacement"),
                }
                Some(*p)
            }
            _ => {
                invalid(issues, "invalid_placement_parent", Some(id), "local placement parent must be a reference or null");
                None
            }
        };
        match rf(row.args.get(1)).and_then(|axis| axis_frame(d,axis,factor.unwrap_or(1.))) {
            Some(frame) if valid_parent_encoding => { locals.insert(id,frame); }
            Some(_) => {}
            None => invalid(issues, "invalid_relative_placement", Some(id), "local placement must reference a valid nondegenerate 2D or 3D axis placement record"),
        }
        edges.insert(id, parent);
    }
    // Memoized iterative walk. Invalid chains never acquire a guessed world
    // transform, while cycles are diagnosed once at their re-entered row.
    let mut finished = BTreeSet::new();
    let mut resolved = BTreeMap::<usize,Plane>::new();
    for &start in edges.keys() {
        let mut pending = Vec::new();
        let mut visiting = BTreeSet::new();
        let mut current = start;
        let mut world = loop {
            if finished.contains(&current) { break resolved.get(&current).copied(); }
            if !visiting.insert(current) {
                invalid(issues, "placement_cycle", Some(current), "cyclic IfcLocalPlacement parent chain");
                break None;
            }
            pending.push(current);
            match edges.get(&current).copied().flatten() {
                Some(parent) if edges.contains_key(&parent) => current = parent,
                Some(_) => break None,
                None => break base,
            }
        };
        for id in pending.into_iter().rev() {
            world = world.and_then(|p| locals.get(&id).and_then(|l| compose(p,*l)));
            if let Some(p) = world { resolved.insert(id,p); }
            finished.insert(id);
        }
    }
    let mut product_frames = BTreeMap::new();
    // Validate actual source product-to-placement links, including opening
    // and filling products; containment is purposefully not consulted.
    for (&id, row) in &d.rows {
        if !matches!(row.keyword.as_str(),
            "IFCSITE" | "IFCBUILDING" | "IFCBUILDINGSTOREY" | "IFCSPACE" |
            "IFCWALL" | "IFCWALLSTANDARDCASE" | "IFCSLAB" | "IFCSLABSTANDARDCASE" |
            "IFCSLABELEMENTEDCASE" | "IFCCOLUMN" | "IFCCOLUMNSTANDARDCASE" |
            "IFCBEAM" | "IFCBEAMSTANDARDCASE" | "IFCDOOR" | "IFCDOORSTANDARDCASE" |
            "IFCWINDOW" | "IFCWINDOWSTANDARDCASE" | "IFCOPENINGELEMENT" |
            "IFCOPENINGSTANDARDCASE" | "IFCROOF" | "IFCFOOTING" | "IFCSTAIR" |
            "IFCSTAIRFLIGHT" | "IFCCURTAINWALL" | "IFCRAILING" | "IFCMEMBER" |
            "IFCPLATE" | "IFCBUILDINGELEMENTPART" | "IFCBUILDINGELEMENTPROXY" |
            "IFCANNOTATION" | "IFCELEMENTASSEMBLY") { continue; }
        match row.args.get(5) {
            Some(V::Null) if matches!(row.args.get(6), Some(V::Null)) => {}
            Some(V::Ref(p)) => match d.rows.get(p).map(|r| r.keyword.as_str()) {
                Some("IFCLOCALPLACEMENT") => {
                    if let Some(&frame) = resolved.get(p) { product_frames.insert(id,frame); }
                }
                Some("IFCGRIDPLACEMENT" | "IFCLINEARPLACEMENT") => unverified(
                    issues, "unverified_product_placement", Some(id), "product uses a non-local placement outside this geometric lint profile"),
                _ => invalid(issues, "invalid_product_placement", Some(id), "product references a missing or incompatible placement"),
            },
            _ => invalid(issues, "invalid_product_placement", Some(id), "product with geometry has no usable object placement"),
        }
    }
    product_frames
}
pub(super) struct LintContext {
    pub length_factor: Option<f64>,
    pub frames: BTreeMap<usize,Plane>,
    pub contexts: BTreeSet<usize>,
}
pub(super) fn check_context(d: &SpfDocument, issues: &mut Vec<LintIssue>) -> LintContext {
    let mut projects = d.rows.iter().filter_map(|(&id, r)| (r.keyword == "IFCPROJECT").then_some(id));
    let project = projects.next();
    if project.is_none() || projects.next().is_some() {
        invalid(issues, "project_count", project, "IFC lint requires exactly one project in the exchange file");
    }
    let (length_factor, contexts, base) = if let Some(project) = project {
        check_spatial(d, project, issues);
        let factor = check_units(d, project, issues);
        let (contexts, base) = model_contexts(d, project, issues, factor);
        (factor, contexts, base)
    } else { (None, BTreeSet::new(), None) };
    let frames = check_placements(d,issues,length_factor,base);
    LintContext { length_factor, contexts, frames }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::read_spf::parse_native_source_spf;

    fn parsed(data: &str) -> SpfDocument {
        parse_native_source_spf(&format!("ISO-10303-21;HEADER;FILE_DESCRIPTION(('x'),'2;1');FILE_NAME('x','1970-01-01T00:00:00',(''),(''),'x','x','');FILE_SCHEMA(('IFC4'));ENDSEC;DATA;{data}ENDSEC;END-ISO-10303-21;")).unwrap()
    }
    const DATA: &str = "
        #1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
        #2=IFCUNITASSIGNMENT((#1));
        #3=IFCPROJECT('0000000000000000000001',$,'Project',$,$,$,$,(#16),#2);
        #4=IFCCARTESIANPOINT((1000.,0.,0.));
        #5=IFCAXIS2PLACEMENT3D(#4,$,$);
        #6=IFCLOCALPLACEMENT($,#5);
        #7=IFCLOCALPLACEMENT(#6,#5);
        #8=IFCSITE('0000000000000000000002',$,'Site',$,$,#6,$,$,.ELEMENT.,$,$,$,$,$);
        #9=IFCBUILDING('0000000000000000000003',$,'Building',$,$,#6,$,$,.ELEMENT.,$,$,$);
        #10=IFCBUILDINGSTOREY('0000000000000000000004',$,'Storey',$,$,#7,$,$,.ELEMENT.,$);
        #11=IFCRELAGGREGATES('0000000000000000000005',$,$,$,#3,(#8));
        #12=IFCRELAGGREGATES('0000000000000000000006',$,$,$,#8,(#9));
        #13=IFCRELAGGREGATES('0000000000000000000007',$,$,$,#9,(#10));
        #14=IFCWALL('0000000000000000000008',$,'Wall',$,$,#6,$,$,.NOTDEFINED.);
        #15=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000009',$,$,$,(#14),#10);
        #16=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-8,#5,$);
        #17=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#16,$,.MODEL_VIEW.,$);
    ";
    #[test]
    fn valid_project_mm_units_and_actual_shared_noncontainment_placements() {
        let mut issues = vec![];
        let context=check_context(&parsed(DATA), &mut issues);
        assert_eq!(context.length_factor, Some(0.001));
        assert_eq!(context.frames[&14], Plane { origin: Vec3::new(2.,0.,0.), ..Plane::xy() });
        assert_eq!(context.contexts, BTreeSet::from([16,17]));
        assert!(issues.is_empty());
        let mut issues = vec![];
        assert_eq!(check_context(&parsed(&DATA.replace(".MILLI.", "$")), &mut issues).length_factor, Some(1.));
        assert!(issues.is_empty());
    }
    #[test]
    fn missing_units_and_placement_cycle_have_specific_ids() {
        let mut issues = vec![];
        let malformed = DATA.replace("(#16),#2)", "(#16),$)").replace("IFCLOCALPLACEMENT($,#5)", "IFCLOCALPLACEMENT(#7,#5)");
        assert_eq!(check_context(&parsed(&malformed), &mut issues).length_factor, None);
        assert!(issues.iter().any(|i| i.code == "missing_units" && i.row == Some(3)));
        assert!(issues.iter().any(|i| i.code == "placement_cycle" && i.row == Some(6)));
    }
}
