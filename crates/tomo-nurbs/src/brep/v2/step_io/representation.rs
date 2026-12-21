use super::*;

pub(super) fn certify_single_representation(
    d: &Data,
    scale: f64,
    rep_kind: &str,
    open: bool,
) -> R<RigidPlacement> {
    certify_single_representation_scoped(d, scale, rep_kind, open, None)
}

pub(super) fn certify_single_representation_scoped(
    d: &Data,
    scale: f64,
    rep_kind: &str,
    open: bool,
    accepted_void_solid: Option<u64>,
) -> R<RigidPlacement> {
    let forbidden = |k: &str| {
        (k.contains("REPRESENTATION_RELATIONSHIP") && k != "SHAPE_REPRESENTATION_RELATIONSHIP")
            || matches!(
                k,
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" | "BREP_WITH_VOIDS" | "FACETED_BREP"
            )
            || (k == "SHELL_BASED_SURFACE_MODEL" && !open)
            || (k.ends_with("SHAPE_REPRESENTATION")
                && !matches!(
                    k,
                    "SHAPE_REPRESENTATION"
                        | "ADVANCED_BREP_SHAPE_REPRESENTATION"
                        | "MANIFOLD_SURFACE_SHAPE_REPRESENTATION"
                ))
    };
    let guard = |k: &str, complex: bool| -> R<()> {
        // These AP214/AP242 entities carry occurrence identity, multiplicity or
        // product structure even when the file has only one geometric prototype
        // and no explicit transform. Do not silently return that prototype.
        if matches!(
            k,
            "ASSEMBLY_COMPONENT_USAGE"
                | "MAKE_FROM_USAGE_OPTION_WITH_REFERENCE_DESIGNATOR"
                | "MULTI_LEVEL_REFERENCE_DESIGNATOR"
                | "NEXT_ASSEMBLY_USAGE_OCCURRENCE"
                | "PROMISSORY_USAGE_OCCURRENCE"
                | "QUANTIFIED_ASSEMBLY_COMPONENT_USAGE"
                | "SPECIFIED_HIGHER_USAGE_OCCURRENCE"
                | "PRODUCT_DEFINITION_OCCURRENCE"
                | "PRODUCT_DEFINITION_OCCURRENCE_REFERENCE"
                | "PRODUCT_DEFINITION_OCCURRENCE_REFERENCE_WITH_LOCAL_REPRESENTATION"
                | "PRODUCT_DEFINITION_SPECIFIED_OCCURRENCE"
        ) {
            return Err(err(format!(
                "assembly occurrence entity not supported: {k}"
            )));
        }
        if complex {
            // Sealed ownership certifies only ordinary topology instances.
            // A partial in a complex row would evade those exact censuses;
            // complex units and geometric contexts remain supported.
            check(
                accepted_void_solid.is_none()
                    || !matches!(
                        k,
                        "TOPOLOGICAL_REPRESENTATION_ITEM"
                            | "CLOSED_SHELL"
                            | "ORIENTED_CLOSED_SHELL"
                            | "OPEN_SHELL"
                            | "MANIFOLD_SOLID_BREP"
                            | "ADVANCED_FACE"
                            | "FACE_OUTER_BOUND"
                            | "FACE_BOUND"
                            | "EDGE_LOOP"
                            | "ORIENTED_EDGE"
                            | "SEAM_EDGE"
                            | "EDGE_CURVE"
                            | "VERTEX_POINT"
                    ),
                "complex topology is not supported for sealed STEP solids",
            )?;
            check(
                !forbidden(k) && k != "SHAPE_REPRESENTATION_RELATIONSHIP",
                "complex representation relationships not supported",
            )
        } else {
            check(!forbidden(k), "mixed or transformed representation")
        }
    };
    for (&id, v) in &d.0 {
        match v {
            Val::Call(k, _) if k == "BREP_WITH_VOIDS" && Some(id) == accepted_void_solid => (),
            Val::Call(k, _) => guard(k, false)?,
            Val::List(parts) => {
                for p in parts {
                    if let Val::Call(k, _) = p {
                        guard(k, true)?;
                    }
                }
            }
            _ => {}
        }
    }
    let plain =
        d.0.values()
            .filter(|v| v.is("SHAPE_REPRESENTATION"))
            .count();
    let mut rel =
        d.0.values()
            .filter(|v| v.is("SHAPE_REPRESENTATION_RELATIONSHIP"));
    let mapped = d.0.values().filter(|v| v.is("MAPPED_ITEM")).count();
    let maps = d.0.values().filter(|v| v.is("REPRESENTATION_MAP")).count();
    let Some(r) = rel.next() else {
        if mapped == 0 {
            check(plain == 0 && maps == 0, "unlinked shape representation")?;
            d.product_link(d.unique(rep_kind)?, true)?;
            return identity();
        }
        check(
            mapped == 1 && maps == 1 && plain == 1,
            "nested/multiple mapping instances",
        )?;
        let part = d.unique("SHAPE_REPRESENTATION")?;
        let outer = d.args(part, "SHAPE_REPRESENTATION", 3)?;
        let mapped_id = d.unique("MAPPED_ITEM")?;
        let items = outer[1].refs()?;
        check(
            items == [mapped_id],
            "only a single mapped part is supported",
        )?;
        let m = d.args(mapped_id, "MAPPED_ITEM", 3)?;
        let map = d.args(m[1].id()?, "REPRESENTATION_MAP", 2)?;
        let child = map[1].id()?;
        check(child == d.unique(rep_kind)?, "nested or non-BREP mapping")?;
        let local = d.args(child, rep_kind, 3)?;
        let origin = map[0].id()?;
        check(
            local[1].refs()?.contains(&origin)
                && d.frame(origin, scale)? == identity()?.frame()
                && local[2].id()? == outer[2].id()?,
            "nonidentity or cross-context mapping source",
        )?;
        d.product_link(part, false)?;
        let trans = d.args(m[2].id()?, "CARTESIAN_TRANSFORMATION_OPERATOR_3D", 8)?;
        check(
            trans[6].real()? == 1.,
            "scaled instance is not a rigid placement",
        )?;
        let dir = |i: usize| -> R<Vec3> { d.triple(trans[i].id()?, "DIRECTION") };
        return Ok(RigidPlacement::try_from(Plane {
            origin: d.triple(trans[5].id()?, "CARTESIAN_POINT")? * scale,
            x_axis: dir(3)?,
            y_axis: dir(4)?,
            normal: dir(7)?,
        })?);
    };
    check(
        mapped == 0 && maps == 0,
        "mixed relationship and mapped placement",
    )?;
    check(
        rel.next().is_none() && plain == 1,
        "multiple shape relationships",
    )?;
    let r = r.args("SHAPE_REPRESENTATION_RELATIONSHIP", 4)?;
    let parent = r[2].id()?;
    let child = r[3].id()?;
    check(
        child == d.unique(rep_kind)?,
        "unrelated shape representation",
    )?;
    let a = d.args(parent, "SHAPE_REPRESENTATION", 3)?;
    let b = d.args(child, rep_kind, 3)?;
    let items = a[1].refs()?;
    check(
        items.len() == 1
            && a[2].id()? == b[2].id()?
            && d.frame(items[0], scale)? == identity()?.frame(),
        "nonidentity parent shape or mismatched context",
    )?;
    d.product_link(parent, false)?;
    identity()
}
