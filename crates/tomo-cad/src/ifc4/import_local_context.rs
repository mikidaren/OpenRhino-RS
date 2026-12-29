//! Local IFC file coordinate context. Unlike the historical inline profile,
//! this reads actual shared placement graphs and SI units, without assuming
//! that the placement hierarchy is identical to spatial containment.
use super::*;

// Placement, direction and unit records are reusable IFC definitions.
// Validate each referenced record even if another owner already used it.
fn shared_row<'a>(
    d: &'a SpfDocument,
    u: &mut BTreeSet<usize>,
    id: usize,
    key: &str,
    arity: usize,
) -> R<&'a [V]> {
    let r = d.rows.get(&id).ok_or_else(bad)?;
    if r.keyword != key || r.args.len() != arity {
        return Err(bad());
    }
    u.insert(id);
    Ok(&r.args)
}
fn require_optional_label(v: &V) -> R<()> {
    match v {
        V::Null => Ok(()),
        V::String(s) if !s.chars().any(char::is_control) => Ok(()),
        _ => Err(bad()),
    }
}
fn vector(d: &SpfDocument, u: &mut BTreeSet<usize>, v: &V, key: &str) -> R<Vec3> {
    let row = shared_row(d, u, rf(v)?, key, 1)?;
    let [x, y, z] = list(&row[0])? else {
        return Err(bad());
    };
    Ok(Vec3::new(num(x)?, num(y)?, num(z)?))
}
fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}
fn unit(v: Vec3) -> R<Vec3> {
    // Scale before computing the norm: finite valid ratios can be very
    // small/large, not themselves the components of a unit direction.
    let scale = v.x.abs().max(v.y.abs()).max(v.z.abs());
    if scale <= 0. || !scale.is_finite() {
        return Err(Ifc4Error::Invalid("zero or invalid IFC direction"));
    }
    let q = Vec3::new(v.x / scale, v.y / scale, v.z / scale);
    let length = q.dot(q).sqrt();
    let result = q * (1. / length);
    if !finite(result) || length <= 0. {
        return Err(Ifc4Error::Invalid("invalid IFC direction"));
    }
    Ok(result)
}
fn proper_frame(origin: Vec3, normal: Vec3, reference: Vec3) -> R<Plane> {
    if !finite(origin) {
        return Err(Ifc4Error::Invalid("nonfinite IFC placement origin"));
    }
    let normal = unit(normal)?;
    let reference = unit(reference)?;
    // IFC Axis2Placement3D defines X as the first projection of its
    // reference direction perpendicular to the Z axis. Cross products
    // avoid catastrophic subtraction for near-parallel finite ratios.
    let y_axis = unit(normal.cross(reference))?;
    let x_axis = unit(y_axis.cross(normal))?;
    let p = Plane { origin, x_axis, y_axis, normal };
    frame_mode(p, true)?;
    Ok(p)
}

pub(super) fn axis_read_local(
    d: &SpfDocument,
    u: &mut BTreeSet<usize>,
    v: &V,
    factor: f64,
) -> R<Plane> {
    let row = shared_row(d, u, rf(v)?, "IFCAXIS2PLACEMENT3D", 3)?;
    let origin = vector(d, u, &row[0], "IFCCARTESIANPOINT")? * factor;
    let normal = if matches!(row[1], V::Null) {
        Vec3::unit_z()
    } else {
        unit(vector(d, u, &row[1], "IFCDIRECTION")?)?
    };
    let x = if matches!(row[2], V::Null) {
        // The IFC default reference X is global X except where collinear
        // with the supplied normal; choose global Y in that special case.
        if normal.cross(Vec3::unit_x()).dot(normal.cross(Vec3::unit_x())) == 0. {
            Vec3::unit_y()
        } else {
            Vec3::unit_x()
        }
    } else {
        vector(d, u, &row[2], "IFCDIRECTION")?
    };
    proper_frame(origin, normal, x)
}
fn compose(parent: Plane, child: Plane) -> R<Plane> {
    let project = |v: Vec3| parent.x_axis * v.x + parent.y_axis * v.y + parent.normal * v.z;
    proper_frame(
        parent.origin + project(child.origin),
        project(child.normal),
        project(child.x_axis),
    )
}

fn prefix_factor(v: &V) -> R<f64> {
    let factor = match v {
        V::Null => 1.,
        V::Enum(s) => match s.trim_matches('.') {
            "EXA" => 1e18, "PETA" => 1e15, "TERA" => 1e12,
            "GIGA" => 1e9, "MEGA" => 1e6, "KILO" => 1e3,
            "HECTO" => 1e2, "DECA" => 1e1, "DECI" => 1e-1,
            "CENTI" => 1e-2, "MILLI" => 1e-3, "MICRO" => 1e-6,
            "NANO" => 1e-9, "PICO" => 1e-12, "FEMTO" => 1e-15,
            "ATTO" => 1e-18,
            _ => return Err(bad()),
        },
        _ => return Err(bad()),
    };
    Ok(factor)
}
fn enum_name(v: &V) -> R<&str> {
    if let V::Enum(s) = v {
        Ok(s.trim_matches('.'))
    } else {
        Err(bad())
    }
}

/// Geometry is always returned in SI metres. Area and volume factors are
/// explicit because the declared units may differ from squared/cubed length.
pub(super) struct LocalContext {
    pub(super) context: usize,
    pub(super) context_rows: BTreeSet<usize>,
    pub(super) length_factor: f64,
    pub(super) area_factor: Option<f64>,
    pub(super) volume_factor: Option<f64>,
    pub(super) precision_m: Option<f64>,
    pub(super) world_frame: Plane,
    placements: BTreeMap<usize, Plane>,
}
impl LocalContext {
    pub(super) fn read(
        d: &SpfDocument,
        u: &mut BTreeSet<usize>,
        context_refs: &V,
        unit_ref: &V,
    ) -> R<Self> {
        let units = shared_row(d, u, rf(unit_ref)?, "IFCUNITASSIGNMENT", 1)?;
        let mut named = BTreeSet::new();
        let mut length_factor = None;
        let mut area_factor = None;
        let mut volume_factor = None;
        for v in list(&units[0])? {
            let id=rf(v)?;
            if d.rows.get(&id).is_some_and(|r|r.keyword=="IFCCONVERSIONBASEDUNIT"
                && r.args.get(1).and_then(|v|enum_name(v).ok())==Some("PLANEANGLEUNIT")) {
                super::super::import_geometry::angle_unit(d,id,u)?;
                if !named.insert("PLANEANGLEUNIT") { return Err(Ifc4Error::Invalid("duplicate IFC plane-angle unit")); }
                continue;
            }
            let s = shared_row(d, u, id, "IFCSIUNIT", 4)?;
            if !matches!(s[0], V::Derived) {
                return Err(bad());
            }
            let kind = enum_name(&s[1])?;
            let name = enum_name(&s[3])?;
            let factor = prefix_factor(&s[2])?;
            if !named.insert(kind) {
                return Err(Ifc4Error::Invalid("duplicate IFC SI unit type"));
            }
            match (kind, name) {
                ("LENGTHUNIT", "METRE") => length_factor = Some(factor),
                ("AREAUNIT", "SQUARE_METRE") => area_factor = Some(factor.powi(2)),
                ("VOLUMEUNIT", "CUBIC_METRE") => volume_factor = Some(factor.powi(3)),
                // These valid auxiliary IFC SI units do not scale the
                // geometry. Their rows and prefixes are still validated.
                ("PLANEANGLEUNIT", "RADIAN") |
                ("SOLIDANGLEUNIT", "STERADIAN") |
                ("MASSUNIT", "GRAM") |
                ("TIMEUNIT", "SECOND") |
                ("ELECTRICCURRENTUNIT", "AMPERE") |
                ("THERMODYNAMICTEMPERATUREUNIT", "KELVIN" | "DEGREE_CELSIUS") |
                ("AMOUNTOFSUBSTANCEUNIT", "MOLE") |
                ("LUMINOUSINTENSITYUNIT", "CANDELA") |
                ("ABSORBEDDOSEUNIT", "GRAY") |
                ("RADIOACTIVITYUNIT", "BECQUEREL") |
                ("DOSEEQUIVALENTUNIT", "SIEVERT") |
                ("ELECTRICCAPACITANCEUNIT", "FARAD") |
                ("ELECTRICCHARGEUNIT", "COULOMB") |
                ("ELECTRICCONDUCTANCEUNIT", "SIEMENS") |
                ("ELECTRICRESISTANCEUNIT", "OHM") |
                ("ELECTRICVOLTAGEUNIT", "VOLT") |
                ("ENERGYUNIT", "JOULE") |
                ("FORCEUNIT", "NEWTON") |
                ("FREQUENCYUNIT", "HERTZ") |
                ("ILLUMINANCEUNIT", "LUX") |
                ("INDUCTANCEUNIT", "HENRY") |
                ("LUMINOUSFLUXUNIT", "LUMEN") |
                ("MAGNETICFLUXDENSITYUNIT", "TESLA") |
                ("MAGNETICFLUXUNIT", "WEBER") |
                ("POWERUNIT", "WATT") |
                ("PRESSUREUNIT", "PASCAL") => {}
                _ => return Err(Ifc4Error::Unsupported("unsupported IFC SI unit declaration")),
            }
        }
        let length_factor = length_factor.ok_or(Ifc4Error::Invalid("missing IFC length unit"))?;
        let [v] = list(context_refs)? else {
            return Err(Ifc4Error::Unsupported("requires one IFC 3D Model context"));
        };
        let context = rf(v)?;
        let c = shared_row(d, u, context, "IFCGEOMETRICREPRESENTATIONCONTEXT", 6)?;
        require_optional_label(&c[0])?;
        exact_text(&c[1], "Model")?;
        if num(&c[2])? != 3. {
            return Err(Ifc4Error::Invalid("IFC Model context is not 3D"));
        }
        let precision_m = if matches!(c[3], V::Null) {
            None
        } else {
            let precision = num(&c[3])? * length_factor;
            if !precision.is_finite() || precision <= 0. {
                return Err(Ifc4Error::Invalid("nonpositive IFC modeling precision"));
            }
            Some(precision)
        };
        let world_frame = axis_read_local(d, u, &c[4], length_factor)?;
        if !matches!(c[5], V::Null) {
            let dir = shared_row(d, u, rf(&c[5])?, "IFCDIRECTION", 1)?;
            let [x,y] = list(&dir[0])? else {
                return Err(bad());
            };
            unit(Vec3::new(num(x)?, num(y)?, 0.))?;
        }
        let mut context_rows = BTreeSet::from([context]);
        // Body/Axis and other view-specific geometric representations often
        // use a subcontext. Validate the explicit schema inheritance and
        // admit only descendants of this actual 3D Model context.
        for (&id, r) in &d.rows {
            if r.keyword != "IFCGEOMETRICREPRESENTATIONSUBCONTEXT" {
                continue;
            }
            // Do not silently consume an unrelated context or its rows.
            if r.args.len() != 10 || rf(&r.args[6])? != context {
                return Err(Ifc4Error::Unsupported("unsupported IFC representation subcontext parent"));
            }
            let a = shared_row(d, u, id, "IFCGEOMETRICREPRESENTATIONSUBCONTEXT", 10)?;
            require_optional_label(&a[0])?;
            require_optional_label(&a[1])?;
            if a[2..6].iter().any(|v| !matches!(v, V::Derived)) {
                return Err(Ifc4Error::Invalid("invalid inherited IFC subcontext fields"));
            }
            if !matches!(a[7], V::Null) && num(&a[7])? <= 0. {
                return Err(Ifc4Error::Invalid("nonpositive IFC subcontext scale"));
            }
            let view = enum_name(&a[8])?;
            if !matches!(view, "GRAPH_VIEW" | "SKETCH_VIEW" | "MODEL_VIEW" | "PLAN_VIEW" |
                "REFLECTED_PLAN_VIEW" | "SECTION_VIEW" | "ELEVATION_VIEW" |
                "USERDEFINED" | "NOTDEFINED") {
                return Err(bad());
            }
            require_optional_label(&a[9])?;
            if view == "USERDEFINED" && matches!(a[9], V::Null) {
                return Err(Ifc4Error::Invalid("USERDEFINED IFC target view requires name"));
            }
            context_rows.insert(id);
        }
        Ok(Self {
            context,
            context_rows,
            length_factor,
            area_factor,
            volume_factor,
            precision_m,
            world_frame,
            placements: BTreeMap::new(),
        })
    }

    pub(super) fn place_read(
        &mut self,
        d: &SpfDocument,
        u: &mut BTreeSet<usize>,
        v: &V,
    ) -> R<(usize, Plane)> {
        let requested = rf(v)?;
        // Follow the actual LocalPlacement graph, not containment. Walk
        // iteratively so even deep valid chains cannot overflow the stack.
        let mut pending = Vec::new();
        let mut visited = BTreeSet::new();
        let mut current = requested;
        let mut world = loop {
            if let Some(&p) = self.placements.get(&current) {
                break p;
            }
            if !visited.insert(current) {
                return Err(Ifc4Error::Invalid("cyclic IFC local placement"));
            }
            let a = shared_row(d, u, current, "IFCLOCALPLACEMENT", 2)?;
            let local = axis_read_local(d, u, &a[1], self.length_factor)?;
            pending.push((current, local));
            if matches!(a[0], V::Null) {
                break self.world_frame;
            }
            current = rf(&a[0])?;
        };
        for (id, local) in pending.into_iter().rev() {
            world = compose(world, local)?;
            self.placements.insert(id, world);
        }
        Ok((requested, world))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(data: &str) -> SpfDocument {
        let text = format!("ISO-10303-21;HEADER;FILE_DESCRIPTION(('x'),'2;1');FILE_NAME('x','1970-01-01T00:00:00',(''),(''),'x','x','');FILE_SCHEMA(('IFC4'));ENDSEC;DATA;{data}ENDSEC;END-ISO-10303-21;");
        parse_native_source_spf(&text).unwrap()
    }

    #[test]
    fn actual_local_mm_context_rotated_shared_placements_and_default_axes() {
        let d = fixture("
            #1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
            #2=IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);
            #3=IFCSIUNIT(*,.VOLUMEUNIT.,.MILLI.,.CUBIC_METRE.);
            #4=IFCUNITASSIGNMENT((#1,#2,#3));
            #5=IFCCARTESIANPOINT((1000.,0.,0.));
            #6=IFCAXIS2PLACEMENT3D(#5,$,$);
            #7=IFCGEOMETRICREPRESENTATIONCONTEXT('Context','Model',3,1.E-5,#6,$);
            #8=IFCCARTESIANPOINT((0.,2000.,0.));
            #9=IFCDIRECTION((0.,0.,8.));
            #10=IFCDIRECTION((1.,1.,0.));
            #11=IFCAXIS2PLACEMENT3D(#8,#9,#10);
            #12=IFCLOCALPLACEMENT($,#11);
            #13=IFCLOCALPLACEMENT(#12,#6);
            #14=IFCLOCALPLACEMENT(#13,#6);
            #15=IFCDIRECTION((1.,0.,0.));
            #16=IFCAXIS2PLACEMENT3D(#5,#15,$);
            #17=IFCLOCALPLACEMENT($,#16);
            #18=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#7,$,.MODEL_VIEW.,$);
            #19=IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Axis','Model',*,*,*,*,#7,$,.PLAN_VIEW.,$);
        ");
        let mut consumed = BTreeSet::new();
        let mut c = LocalContext::read(&d, &mut consumed, &V::List(vec![V::Ref(7)]), &V::Ref(4)).unwrap();
        assert_eq!(c.length_factor, 0.001);
        assert_eq!(c.context_rows, BTreeSet::from([7, 18, 19]));
        assert_eq!(c.area_factor, Some(1.));
        assert!((c.volume_factor.unwrap() - 1e-9).abs() < 1e-20);
        assert!((c.precision_m.unwrap() - 1e-8).abs() < 1e-20);
        let (_, child) = c.place_read(&d, &mut consumed, &V::Ref(14)).unwrap();
        assert!((child.origin.x - (1. + 2f64.sqrt())).abs() < 1e-9);
        assert!((child.origin.y - (2. + 2f64.sqrt())).abs() < 1e-9);
        let (_, shared) = c.place_read(&d, &mut consumed, &V::Ref(12)).unwrap();
        assert_eq!(shared.origin, Vec3::new(1., 2., 0.));
        let (_, side) = c.place_read(&d, &mut consumed, &V::Ref(17)).unwrap();
        assert_eq!(side.normal, Vec3::unit_x());
        assert_eq!(side.x_axis, Vec3::unit_y());
        assert_eq!(consumed.len(), d.rows.len());
    }

    #[test]
    fn local_placement_cycle_and_explicit_parallel_axes_fail() {
        let d = fixture("
            #1=IFCCARTESIANPOINT((0.,0.,0.));
            #2=IFCAXIS2PLACEMENT3D(#1,$,$);
            #3=IFCLOCALPLACEMENT(#4,#2);
            #4=IFCLOCALPLACEMENT(#3,#2);
            #5=IFCDIRECTION((0.,0.,1.));
            #6=IFCAXIS2PLACEMENT3D(#1,#5,#5);
        ");
        let mut c = LocalContext {
            context: 0, context_rows: BTreeSet::new(), length_factor: 1., area_factor: None, volume_factor: None,
            precision_m: None, world_frame: Plane::xy(), placements: BTreeMap::new(),
        };
        let mut consumed = BTreeSet::new();
        assert!(c.place_read(&d, &mut consumed, &V::Ref(3)).is_err());
        assert!(axis_read_local(&d, &mut consumed, &V::Ref(6), 1.).is_err());
    }
}
