//! Read-only source evidence; this does not turn authored nominal values,
//! quantities, styles, or layer thicknesses into native geometry certificates.
use super::*;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum IfcSourceMetadataValue {
    Null,
    Derived,
    Ref(usize),
    String(String),
    Integer(i64),
    Real(f64),
    Enum(String),
    List(Vec<IfcSourceMetadataValue>),
    Typed(String, Vec<IfcSourceMetadataValue>),
}
impl From<&V> for IfcSourceMetadataValue {
    fn from(v: &V) -> Self {
        match v {
            V::Null => Self::Null,
            V::Derived => Self::Derived,
            V::Ref(n) => Self::Ref(*n),
            V::String(s) => Self::String(s.clone()),
            V::Integer(i) => Self::Integer(*i),
            V::Real(x) => Self::Real(*x),
            V::Enum(s) => Self::Enum(s.clone()),
            V::List(xs) => Self::List(xs.iter().map(Self::from).collect()),
            V::Typed(k, xs) => Self::Typed(k.clone(), xs.iter().map(Self::from).collect()),
        }
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct IfcSourceMetadataRow {
    pub row: usize,
    pub keyword: String,
    pub values: Vec<IfcSourceMetadataValue>,
}

#[derive(Default)]
pub(super) struct LocalSourceMetadata {
    pub rows: Vec<IfcSourceMetadataRow>,
    pub consumed_relations: BTreeSet<usize>,
    /// One source relationship and all actual non-null materials of its
    /// layer set. No inferred "dominant" material for multilayer walls.
    pub material_usage: BTreeMap<usize, (String, Vec<usize>)>,
}

fn invalid() -> Ifc4Error {
    Ifc4Error::Unsupported(
        "malformed or unverified IFC property, quantity, style or material metadata",
    )
}
fn optional_text(v: &V) -> R<()> {
    match v {
        V::Null => Ok(()),
        _ => txt(v).map(|_| ()),
    }
}
fn enum_member(v: &V, members: &[&str]) -> R<()> {
    match v {
        V::Enum(s) if members.contains(&s.as_str()) => Ok(()),
        _ => Err(invalid()),
    }
}
fn boolean(v: &V, logical: bool) -> R<()> {
    enum_member(
        v,
        if logical {
            &["T", "F", "U"]
        } else {
            &["T", "F"]
        },
    )
}
fn optional_bool(v: &V, logical: bool) -> R<()> {
    if matches!(v, V::Null) {
        Ok(())
    } else {
        boolean(v, logical)
    }
}
fn product(k: &str) -> bool {
    matches!(
        k,
        "IFCWALL"
            | "IFCWALLSTANDARDCASE"
            | "IFCSLAB"
            | "IFCROOF"
            | "IFCBUILDINGELEMENTPROXY"
            | "IFCCOLUMN"
            | "IFCBEAM"
            | "IFCCURTAINWALL"
            | "IFCDOOR"
            | "IFCWINDOW"
            | "IFCFOOTING"
            | "IFCSTAIR"
            | "IFCSTAIRFLIGHT"
            | "IFCRAILING"
            | "IFCMEMBER"
            | "IFCPLATE"
            | "IFCBUILDINGELEMENTPART"
            | "IFCOPENINGELEMENT"
            | "IFCBUILDINGSTOREY"
            | "IFCBUILDING"
            | "IFCSITE"
            | "IFCPROJECT"
    )
}
fn refs(v: &V) -> R<Vec<usize>> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for v in list(v)? {
        let n = rf(v)?;
        if !seen.insert(n) {
            return Err(invalid());
        }
        result.push(n);
    }
    if result.is_empty() {
        return Err(invalid());
    }
    Ok(result)
}
fn row_ref(d: &SpfDocument, n: usize) -> R<&super::super::read_spf::SpfRow> {
    d.rows.get(&n).ok_or_else(invalid)
}

pub(super) fn source_metadata_row(d: &SpfDocument, n: usize) -> R<IfcSourceMetadataRow> {
    let r = row_ref(d, n)?;
    Ok(IfcSourceMetadataRow {
        row: n,
        keyword: r.keyword.clone(),
        values: r.args.iter().map(Into::into).collect(),
    })
}

struct Reader<'a, 'b> {
    d: &'a SpfDocument,
    consumed: &'b mut BTreeSet<usize>,
    ids: &'b mut BTreeSet<u128>,
    metadata: LocalSourceMetadata,
    retained: BTreeSet<usize>,
    validated: BTreeSet<usize>,
    type_members: BTreeSet<usize>,
    type_objects: BTreeSet<usize>,
    project_units: BTreeSet<usize>,
}
impl<'a> Reader<'a, '_> {
    fn legacy(&self) -> bool {
        self.d.schema == IfcSourceSchema::Ifc2x3
    }
    fn retain(&mut self, n: usize, consume: bool) -> R<()> {
        if consume {
            self.consumed.insert(n);
            self.validated.insert(n);
        }
        if self.retained.insert(n) {
            self.metadata.rows.push(source_metadata_row(self.d, n)?);
        }
        Ok(())
    }
    fn root(&mut self, n: usize, a: &[V]) -> R<String> {
        if self.validated.contains(&n) {
            uuid(&a[0])
        } else {
            common_local(self.d, self.consumed, a, self.ids)
        }
    }
    fn unit(&mut self, v: &V, expected: Option<&str>) -> R<()> {
        if matches!(v, V::Null) {
            return Ok(());
        }
        let n = rf(v)?;
        let r = row_ref(self.d, n)?;
        // Named SI units are commonly shared with the project assignment.
        // Distinguish unit-bearing quantities from dimensionless labels; no
        // conversion is asserted here because these values are source-only.
        if r.keyword != "IFCSIUNIT" || r.args.len() != 4 || !matches!(r.args[0], V::Derived) {
            return Err(invalid());
        }
        let kind = match &r.args[1] {
            V::Enum(s) => s.as_str(),
            _ => return Err(invalid()),
        };
        if expected != Some(kind) {
            return Err(invalid());
        }
        let unit_name = match kind {
            "LENGTHUNIT" => "METRE",
            "AREAUNIT" => "SQUARE_METRE",
            "VOLUMEUNIT" => "CUBIC_METRE",
            "MASSUNIT" => "GRAM",
            "TIMEUNIT" => "SECOND",
            "PLANEANGLEUNIT" => "RADIAN",
            "THERMODYNAMICTEMPERATUREUNIT" => "KELVIN",
            "FORCEUNIT" => "NEWTON",
            "PRESSUREUNIT" => "PASCAL",
            "POWERUNIT" => "WATT",
            "ENERGYUNIT" => "JOULE",
            _ => return Err(invalid()),
        };
        en(&r.args[3], unit_name)?;
        if !matches!(r.args[2], V::Null) {
            enum_member(
                &r.args[2],
                &[
                    "EXA", "PETA", "TERA", "GIGA", "MEGA", "KILO", "HECTO", "DECA", "DECI",
                    "CENTI", "MILLI", "MICRO", "NANO", "PICO", "FEMTO", "ATTO",
                ],
            )?;
        }
        // The project unit loop may also own this record. Retention is
        // idempotent; mark unit as semantically checked without taking row().
        self.retain(n, false)?;
        if !self.project_units.contains(&n) {
            self.consumed.insert(n);
        }
        Ok(())
    }
    fn value(&mut self, v: &V, unit: &V) -> R<()> {
        if matches!(v, V::Null) {
            return self.unit(unit, None);
        }
        let V::Typed(k, xs) = v else {
            return Err(invalid());
        };
        let [x] = xs.as_slice() else {
            return Err(invalid());
        };
        let kind = k.as_str();
        let mut expected = None;
        match kind {
            "IFCLABEL"
            | "IFCIDENTIFIER"
            | "IFCTEXT"
            | "IFCDESCRIPTIVEMEASURE"
            | "IFCDATE"
            | "IFCDATETIME"
            | "IFCTIME"
            | "IFCDURATION"
            | "IFCURIREFERENCE" => {
                let text = txt(x)?;
                if matches!(kind, "IFCLABEL" | "IFCIDENTIFIER") && text.chars().count() > 255 {
                    return Err(invalid());
                }
            }
            "IFCBOOLEAN" => boolean(x, false)?,
            "IFCLOGICAL" => boolean(x, true)?,
            "IFCINTEGER" | "IFCPOSITIVEINTEGER" => {
                let V::Integer(i) = x else {
                    return Err(invalid());
                };
                if kind == "IFCPOSITIVEINTEGER" && *i <= 0 {
                    return Err(invalid());
                }
            }
            "IFCREAL"
            | "IFCNUMBER"
            | "IFCPARAMETERVALUE"
            | "IFCRATIOMEASURE"
            | "IFCPOSITIVERATIOMEASURE"
            | "IFCNORMALISEDRATIOMEASURE"
            | "IFCCOUNTMEASURE" => {
                let n = num(x)?;
                if (kind == "IFCPOSITIVERATIOMEASURE" && n <= 0.)
                    || (kind == "IFCNORMALISEDRATIOMEASURE" && !(0.0..=1.0).contains(&n))
                    || (kind == "IFCCOUNTMEASURE" && n < 0.)
                {
                    return Err(invalid());
                }
            }
            _ => {
                expected = Some(match kind {
                    "IFCLENGTHMEASURE"
                    | "IFCPOSITIVELENGTHMEASURE"
                    | "IFCNONNEGATIVELENGTHMEASURE" => "LENGTHUNIT",
                    "IFCAREAMEASURE" => "AREAUNIT",
                    "IFCVOLUMEMEASURE" => "VOLUMEUNIT",
                    "IFCMASSMEASURE" => "MASSUNIT",
                    "IFCTIMEMEASURE" => "TIMEUNIT",
                    "IFCPLANEANGLEMEASURE" | "IFCPOSITIVEPLANEANGLEMEASURE" => "PLANEANGLEUNIT",
                    "IFCTHERMODYNAMICTEMPERATUREMEASURE" => "THERMODYNAMICTEMPERATUREUNIT",
                    "IFCFORCEMEASURE" => "FORCEUNIT",
                    "IFCPRESSUREMEASURE" => "PRESSUREUNIT",
                    "IFCPOWERMEASURE" => "POWERUNIT",
                    "IFCENERGYMEASURE" => "ENERGYUNIT",
                    _ => return Err(invalid()),
                });
                let n = num(x)?;
                if kind.starts_with("IFCPOSITIVE") && n <= 0.
                    || kind.starts_with("IFCNONNEGATIVE") && n < 0.
                {
                    return Err(invalid());
                }
            }
        }
        self.unit(unit, expected)
    }

    fn property_set(&mut self, n: usize) -> R<()> {
        if self.validated.contains(&n) {
            return Ok(());
        }
        let r = row_ref(self.d, n)?;
        let a = &r.args;
        match r.keyword.as_str() {
            "IFCPROPERTYSET" if a.len() == 5 => {
                self.root(n, a)?;
                txt(&a[2])?;
                optional_text(&a[3])?;
                let mut names = BTreeSet::new();
                for x in refs(&a[4])? {
                    let p = row_ref(self.d, x)?;
                    if p.keyword != "IFCPROPERTYSINGLEVALUE" || p.args.len() != 4 {
                        return Err(invalid());
                    }
                    if !names.insert(txt(&p.args[0])?) {
                        return Err(invalid());
                    }
                    optional_text(&p.args[1])?;
                    self.value(&p.args[2], &p.args[3])?;
                    self.retain(x, true)?;
                }
            }
            "IFCELEMENTQUANTITY" if a.len() == 6 => {
                self.root(n, a)?;
                txt(&a[2])?;
                optional_text(&a[3])?;
                optional_text(&a[4])?;
                let mut names = BTreeSet::new();
                for x in refs(&a[5])? {
                    let p = row_ref(self.d, x)?;
                    if p.args.len() != if self.legacy() { 4 } else { 5 } {
                        return Err(invalid());
                    }
                    let expected = match p.keyword.as_str() {
                        "IFCQUANTITYLENGTH" => Some("LENGTHUNIT"),
                        "IFCQUANTITYAREA" => Some("AREAUNIT"),
                        "IFCQUANTITYVOLUME" => Some("VOLUMEUNIT"),
                        "IFCQUANTITYWEIGHT" => Some("MASSUNIT"),
                        "IFCQUANTITYTIME" => Some("TIMEUNIT"),
                        "IFCQUANTITYCOUNT" => None,
                        _ => return Err(invalid()),
                    };
                    if !names.insert(txt(&p.args[0])?) || num(&p.args[3])? < 0. {
                        return Err(invalid());
                    }
                    optional_text(&p.args[1])?;
                    self.unit(&p.args[2], expected)?;
                    if !self.legacy() {
                        optional_text(&p.args[4])?;
                    }
                    self.retain(x, true)?;
                }
            }
            _ => return Err(invalid()),
        }
        self.retain(n, true)
    }

    fn type_object(&mut self, n: usize, child: &str) -> R<()> {
        let r = row_ref(self.d, n)?;
        let a = &r.args;
        let door = child == "IFCDOOR";
        let style = matches!(r.keyword.as_str(), "IFCDOORSTYLE" | "IFCWINDOWSTYLE");
        let child_base = if child == "IFCWALLSTANDARDCASE" {
            "IFCWALL"
        } else {
            child
        };
        if style {
            if !matches!(
                (child, r.keyword.as_str()),
                ("IFCDOOR", "IFCDOORSTYLE") | ("IFCWINDOW", "IFCWINDOWSTYLE")
            ) || a.len() != 12
            {
                return Err(invalid());
            }
        } else if r.keyword != format!("{child_base}TYPE")
            || (door || child == "IFCWINDOW") && self.legacy()
            || a.len() != if door || child == "IFCWINDOW" { 13 } else { 10 }
            || type_predefined_values(self.legacy(), r.keyword.as_str()).is_none()
        {
            return Err(invalid());
        }
        if self.validated.contains(&n) {
            return Ok(());
        }
        self.root(n, a)?;
        for i in [2, 3, 4, 7] {
            optional_text(&a[i])?;
        }
        if !matches!(a[5], V::Null) {
            for p in refs(&a[5])? {
                self.property_set(p)?;
            }
        }
        // Representation maps would define additional geometry, not purely
        // nominal metadata. The existing native Body admission must handle
        // mapped representations explicitly before those are consumed.
        null(&a[6])?;
        if !style {
            optional_text(&a[8])?;
            enum_member(
                &a[9],
                type_predefined_values(self.legacy(), r.keyword.as_str()).ok_or_else(invalid)?,
            )?;
            if matches!(&a[9],V::Enum(k) if k=="USERDEFINED") && matches!(a[8], V::Null) {
                return Err(invalid());
            }
            if door || child == "IFCWINDOW" {
                enum_member(
                    &a[10],
                    if door {
                        &[
                            "SINGLE_SWING_LEFT",
                            "SINGLE_SWING_RIGHT",
                            "DOUBLE_DOOR_SINGLE_SWING",
                            "DOUBLE_DOOR_SINGLE_SWING_OPPOSITE_LEFT",
                            "DOUBLE_DOOR_SINGLE_SWING_OPPOSITE_RIGHT",
                            "DOUBLE_SWING_LEFT",
                            "DOUBLE_SWING_RIGHT",
                            "DOUBLE_DOOR_DOUBLE_SWING",
                            "SLIDING_TO_LEFT",
                            "SLIDING_TO_RIGHT",
                            "DOUBLE_DOOR_SLIDING",
                            "FOLDING_TO_LEFT",
                            "FOLDING_TO_RIGHT",
                            "DOUBLE_DOOR_FOLDING",
                            "REVOLVING",
                            "ROLLINGUP",
                            "SWING_FIXED_LEFT",
                            "SWING_FIXED_RIGHT",
                            "USERDEFINED",
                            "NOTDEFINED",
                        ]
                    } else {
                        &[
                            "SINGLE_PANEL",
                            "DOUBLE_PANEL_VERTICAL",
                            "DOUBLE_PANEL_HORIZONTAL",
                            "TRIPLE_PANEL_VERTICAL",
                            "TRIPLE_PANEL_BOTTOM",
                            "TRIPLE_PANEL_TOP",
                            "TRIPLE_PANEL_LEFT",
                            "TRIPLE_PANEL_RIGHT",
                            "TRIPLE_PANEL_HORIZONTAL",
                            "USERDEFINED",
                            "NOTDEFINED",
                        ]
                    },
                )?;
                optional_bool(&a[11], false)?;
                optional_text(&a[12])?;
                if matches!(&a[10],V::Enum(k) if k=="USERDEFINED") && matches!(a[12], V::Null) {
                    return Err(invalid());
                }
            }
            return self.retain(n, true);
        }
        let (construction, operation) = if door { (&a[9], &a[8]) } else { (&a[8], &a[9]) };
        enum_member(
            construction,
            if door {
                &[
                    "ALUMINIUM",
                    "HIGH_GRADE_STEEL",
                    "STEEL",
                    "WOOD",
                    "ALUMINIUM_WOOD",
                    "ALUMINIUM_PLASTIC",
                    "PLASTIC",
                    "USERDEFINED",
                    "NOTDEFINED",
                ]
            } else {
                &[
                    "ALUMINIUM",
                    "HIGH_GRADE_STEEL",
                    "STEEL",
                    "WOOD",
                    "ALUMINIUM_WOOD",
                    "PLASTIC",
                    "OTHER_CONSTRUCTION",
                    "NOTDEFINED",
                ]
            },
        )?;
        enum_member(
            operation,
            if door {
                &[
                    "SINGLE_SWING_LEFT",
                    "SINGLE_SWING_RIGHT",
                    "DOUBLE_DOOR_SINGLE_SWING",
                    "DOUBLE_DOOR_SINGLE_SWING_OPPOSITE_LEFT",
                    "DOUBLE_DOOR_SINGLE_SWING_OPPOSITE_RIGHT",
                    "DOUBLE_SWING_LEFT",
                    "DOUBLE_SWING_RIGHT",
                    "DOUBLE_DOOR_DOUBLE_SWING",
                    "SLIDING_TO_LEFT",
                    "SLIDING_TO_RIGHT",
                    "DOUBLE_DOOR_SLIDING",
                    "FOLDING_TO_LEFT",
                    "FOLDING_TO_RIGHT",
                    "DOUBLE_DOOR_FOLDING",
                    "REVOLVING",
                    "ROLLINGUP",
                    "USERDEFINED",
                    "NOTDEFINED",
                ]
            } else {
                &[
                    "SINGLE_PANEL",
                    "DOUBLE_PANEL_VERTICAL",
                    "DOUBLE_PANEL_HORIZONTAL",
                    "TRIPLE_PANEL_VERTICAL",
                    "TRIPLE_PANEL_BOTTOM",
                    "TRIPLE_PANEL_TOP",
                    "TRIPLE_PANEL_LEFT",
                    "TRIPLE_PANEL_RIGHT",
                    "TRIPLE_PANEL_HORIZONTAL",
                    "USERDEFINED",
                    "NOTDEFINED",
                ]
            },
        )?;
        boolean(&a[10], false)?;
        boolean(&a[11], false)?;
        self.retain(n, true)
    }

    fn layer_set(&mut self, n: usize) -> R<Vec<usize>> {
        let r = row_ref(self.d, n)?;
        let a = &r.args;
        if r.keyword != "IFCMATERIALLAYERSET" || a.len() != if self.legacy() { 2 } else { 3 } {
            return Err(invalid());
        }
        optional_text(&a[1])?;
        if !self.legacy() {
            optional_text(&a[2])?;
        }
        let mut materials = BTreeSet::new();
        for x in refs(&a[0])? {
            let p = row_ref(self.d, x)?;
            let b = &p.args;
            if p.keyword != "IFCMATERIALLAYER"
                || b.len() != if self.legacy() { 3 } else { 7 }
                || num(&b[1])? < 0.
            {
                return Err(invalid());
            }
            optional_bool(&b[2], true)?;
            if !matches!(b[0], V::Null) {
                let m = rf(&b[0])?;
                let material = row_ref(self.d, m)?;
                if material.keyword != "IFCMATERIAL"
                    || material.args.len() != if self.legacy() { 1 } else { 3 }
                {
                    return Err(invalid());
                }
                txt(&material.args[0])?;
                materials.insert(m);
                self.retain(m, false)?;
            }
            if !self.legacy() {
                for i in 3..6 {
                    optional_text(&b[i])?;
                }
                if !matches!(b[6], V::Null)
                    && !matches!(b[6],V::Integer(i) if (0..=100).contains(&i))
                {
                    return Err(invalid());
                }
            }
            self.retain(x, true)?;
        }
        self.retain(n, true)?;
        Ok(materials.into_iter().collect())
    }

    fn layer_usage(&mut self, n: usize) -> R<Vec<usize>> {
        let r = row_ref(self.d, n)?;
        let a = &r.args;
        if r.keyword == "IFCMATERIAL" {
            if a.len() != if self.legacy() { 1 } else { 3 } {
                return Err(invalid());
            }
            txt(&a[0])?;
            for v in &a[1..] {
                optional_text(v)?;
            }
            self.retain(n, false)?;
            return Ok(vec![n]);
        }
        if r.keyword == "IFCMATERIALLAYERSET" {
            return self.layer_set(n);
        }
        if r.keyword != "IFCMATERIALLAYERSETUSAGE" || a.len() != if self.legacy() { 4 } else { 5 } {
            return Err(invalid());
        }
        let materials = self.layer_set(rf(&a[0])?)?;
        enum_member(&a[1], &["AXIS1", "AXIS2", "AXIS3"])?;
        enum_member(&a[2], &["POSITIVE", "NEGATIVE"])?;
        num(&a[3])?;
        if !self.legacy() && !matches!(a[4], V::Null) && num(&a[4])? <= 0. {
            return Err(invalid());
        }
        self.retain(n, true)?;
        Ok(materials)
    }
}

fn old_label_set(
    d: &SpfDocument,
    a: &[V],
    relation_count: &BTreeMap<usize, usize>,
    property_count: &BTreeMap<usize, usize>,
) -> bool {
    if d.schema != IfcSourceSchema::Ifc2x3
        || a.len() != 6
        || !matches!(a[2], V::Null)
        || !matches!(a[3], V::Null)
    {
        return false;
    }
    let Ok(members) = refs(&a[4]) else {
        return false;
    };
    let [child] = members.as_slice() else {
        return false;
    };
    let Ok(r) = row_ref(d, *child) else {
        return false;
    };
    if !matches!(r.keyword.as_str(), "IFCWALL" | "IFCBUILDINGELEMENTPROXY") {
        return false;
    }
    let Ok(set) = rf(&a[5]) else {
        return false;
    };
    let Ok(p) = row_ref(d, set) else {
        return false;
    };
    if p.keyword != "IFCPROPERTYSET"
        || p.args.len() != 5
        || !matches!(p.args[3], V::Null)
        || relation_count.get(&set) != Some(&1)
    {
        return false;
    }
    let Ok(properties) = refs(&p.args[4]) else {
        return false;
    };
    properties.into_iter().all(|n|{
        let Ok(r)=row_ref(d,n)else{return false;};
        property_count.get(&n)==Some(&1) && r.keyword=="IFCPROPERTYSINGLEVALUE"&&r.args.len()==4&&
        matches!(r.args[1],V::Null)&&matches!(r.args[3],V::Null)&&
        matches!(&r.args[2],V::Typed(k,v) if k=="IFCLABEL"&& matches!(v.as_slice(),[V::String(_)]))
    })
}

pub(super) fn read_local_source_metadata(
    d: &SpfDocument,
    u: &mut BTreeSet<usize>,
    ids: &mut BTreeSet<u128>,
) -> R<LocalSourceMetadata> {
    let mut relation_count = BTreeMap::new();
    let mut property_count = BTreeMap::new();
    let mut project_units = BTreeSet::new();
    for r in d.rows.values() {
        if r.keyword == "IFCUNITASSIGNMENT" && r.args.len() == 1 {
            project_units.extend(refs(&r.args[0])?);
        }
        if r.keyword == "IFCRELDEFINESBYPROPERTIES" && r.args.len() == 6 {
            if let Ok(n) = rf(&r.args[5]) {
                *relation_count.entry(n).or_insert(0) += 1;
            }
        }
        if r.keyword == "IFCPROPERTYSET" && r.args.len() == 5 {
            if let Ok(xs) = list(&r.args[4]) {
                for x in xs {
                    if let Ok(n) = rf(x) {
                        *property_count.entry(n).or_insert(0) += 1;
                    }
                }
            }
        }
    }
    let mut reader = Reader {
        d,
        consumed: u,
        ids,
        metadata: LocalSourceMetadata::default(),
        retained: BTreeSet::new(),
        validated: BTreeSet::new(),
        type_members: BTreeSet::new(),
        type_objects: BTreeSet::new(),
        project_units,
    };
    let mut seen_properties = BTreeSet::new();
    for (&n, r) in &d.rows {
        if !matches!(
            r.keyword.as_str(),
            "IFCRELDEFINESBYPROPERTIES" | "IFCRELDEFINESBYTYPE" | "IFCRELASSOCIATESMATERIAL"
        ) {
            continue;
        }
        let a = &r.args;
        if a.len() != 6 {
            return Err(invalid());
        }
        let definition = rf(&a[5])?;
        let def = row_ref(d, definition)?;
        if r.keyword == "IFCRELASSOCIATESMATERIAL"
            && def.keyword == "IFCMATERIAL"
            && refs(&a[4])?.len() == 1
            && matches!(a[2], V::Null)
            && matches!(a[3], V::Null)
        {
            continue;
        }
        if r.keyword == "IFCRELDEFINESBYPROPERTIES" {
            // Keep original independently measured geometry certificate.
            if !reader.legacy()
                && def.keyword == "IFCELEMENTQUANTITY"
                && matches!(def.args.get(2),Some(V::String(s)) if s=="TOMO3D_GeometryCertificate")
            {
                continue;
            }
            if old_label_set(d, a, &relation_count, &property_count) {
                continue;
            }
        }
        let members = refs(&a[4])?;
        for child in &members {
            if !product(&row_ref(d, *child)?.keyword) {
                return Err(invalid());
            }
        }
        let guid = reader.root(n, a)?;
        optional_text(&a[2])?;
        optional_text(&a[3])?;
        match r.keyword.as_str() {
            "IFCRELDEFINESBYPROPERTIES" => {
                reader.property_set(definition)?;
                for child in members {
                    if !seen_properties.insert((child, definition)) {
                        return Err(invalid());
                    }
                }
            }
            "IFCRELDEFINESBYTYPE" => {
                if !reader.type_objects.insert(definition) {
                    return Err(invalid());
                }
                for child in members {
                    if !reader.type_members.insert(child) {
                        return Err(invalid());
                    }
                    reader.type_object(definition, &row_ref(d, child)?.keyword)?;
                }
            }
            "IFCRELASSOCIATESMATERIAL" => {
                let materials = reader.layer_usage(definition)?;
                for child in members {
                    if reader
                        .metadata
                        .material_usage
                        .insert(child, (guid.clone(), materials.clone()))
                        .is_some()
                    {
                        return Err(invalid());
                    }
                }
            }
            _ => return Err(invalid()),
        }
        reader.retain(n, true)?;
        reader.metadata.consumed_relations.insert(n);
    }
    reader.metadata.rows.sort_by_key(|r| r.row);
    Ok(reader.metadata)
}

// Version-specific EXPRESS enumeration values; independently inspected with IfcOpenShell.
fn type_predefined_values(legacy: bool, kind: &str) -> Option<&'static [&'static str]> {
    match (legacy, kind) {
        (true, "IFCWALLTYPE") => Some(&[
            "STANDARD",
            "POLYGONAL",
            "SHEAR",
            "ELEMENTEDWALL",
            "PLUMBINGWALL",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (true, "IFCSLABTYPE") => Some(&[
            "FLOOR",
            "ROOF",
            "LANDING",
            "BASESLAB",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (true, "IFCBUILDINGELEMENTPROXYTYPE") => Some(&["USERDEFINED", "NOTDEFINED"]),
        (true, "IFCMEMBERTYPE") => Some(&[
            "BRACE",
            "CHORD",
            "COLLAR",
            "MEMBER",
            "MULLION",
            "PLATE",
            "POST",
            "PURLIN",
            "RAFTER",
            "STRINGER",
            "STRUT",
            "STUD",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (true, "IFCPLATETYPE") => Some(&["CURTAIN_PANEL", "SHEET", "USERDEFINED", "NOTDEFINED"]),
        (true, "IFCCURTAINWALLTYPE") => Some(&["USERDEFINED", "NOTDEFINED"]),
        (true, "IFCRAILINGTYPE") => Some(&[
            "HANDRAIL",
            "GUARDRAIL",
            "BALUSTRADE",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (true, "IFCCOLUMNTYPE") => Some(&["COLUMN", "USERDEFINED", "NOTDEFINED"]),
        (true, "IFCBEAMTYPE") => Some(&[
            "BEAM",
            "JOIST",
            "LINTEL",
            "T_BEAM",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (true, "IFCSTAIRFLIGHTTYPE") => Some(&[
            "STRAIGHT",
            "WINDER",
            "SPIRAL",
            "CURVED",
            "FREEFORM",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCWALLTYPE") => Some(&[
            "MOVABLE",
            "PARAPET",
            "PARTITIONING",
            "PLUMBINGWALL",
            "SHEAR",
            "SOLIDWALL",
            "STANDARD",
            "POLYGONAL",
            "ELEMENTEDWALL",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCSLABTYPE") => Some(&[
            "FLOOR",
            "ROOF",
            "LANDING",
            "BASESLAB",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCROOFTYPE") => Some(&[
            "FLAT_ROOF",
            "SHED_ROOF",
            "GABLE_ROOF",
            "HIP_ROOF",
            "HIPPED_GABLE_ROOF",
            "GAMBREL_ROOF",
            "MANSARD_ROOF",
            "BARREL_ROOF",
            "RAINBOW_ROOF",
            "BUTTERFLY_ROOF",
            "PAVILION_ROOF",
            "DOME_ROOF",
            "FREEFORM",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCBUILDINGELEMENTPROXYTYPE") => Some(&[
            "COMPLEX",
            "ELEMENT",
            "PARTIAL",
            "PROVISIONFORVOID",
            "PROVISIONFORSPACE",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCMEMBERTYPE") => Some(&[
            "BRACE",
            "CHORD",
            "COLLAR",
            "MEMBER",
            "MULLION",
            "PLATE",
            "POST",
            "PURLIN",
            "RAFTER",
            "STRINGER",
            "STRUT",
            "STUD",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCPLATETYPE") => Some(&["CURTAIN_PANEL", "SHEET", "USERDEFINED", "NOTDEFINED"]),
        (false, "IFCCURTAINWALLTYPE") => Some(&["USERDEFINED", "NOTDEFINED"]),
        (false, "IFCRAILINGTYPE") => Some(&[
            "HANDRAIL",
            "GUARDRAIL",
            "BALUSTRADE",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCCOLUMNTYPE") => Some(&["COLUMN", "PILASTER", "USERDEFINED", "NOTDEFINED"]),
        (false, "IFCBEAMTYPE") => Some(&[
            "BEAM",
            "JOIST",
            "HOLLOWCORE",
            "LINTEL",
            "SPANDREL",
            "T_BEAM",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCFOOTINGTYPE") => Some(&[
            "CAISSON_FOUNDATION",
            "FOOTING_BEAM",
            "PAD_FOOTING",
            "PILE_CAP",
            "STRIP_FOOTING",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCSTAIRTYPE") => Some(&[
            "STRAIGHT_RUN_STAIR",
            "TWO_STRAIGHT_RUN_STAIR",
            "QUARTER_WINDING_STAIR",
            "QUARTER_TURN_STAIR",
            "HALF_WINDING_STAIR",
            "HALF_TURN_STAIR",
            "TWO_QUARTER_WINDING_STAIR",
            "TWO_QUARTER_TURN_STAIR",
            "THREE_QUARTER_WINDING_STAIR",
            "THREE_QUARTER_TURN_STAIR",
            "SPIRAL_STAIR",
            "DOUBLE_RETURN_STAIR",
            "CURVED_RUN_STAIR",
            "TWO_CURVED_RUN_STAIR",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCSTAIRFLIGHTTYPE") => Some(&[
            "STRAIGHT",
            "WINDER",
            "SPIRAL",
            "CURVED",
            "FREEFORM",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        (false, "IFCBUILDINGELEMENTPARTTYPE") => {
            Some(&["INSULATION", "PRECASTPANEL", "USERDEFINED", "NOTDEFINED"])
        }
        (false, "IFCDOORTYPE") => Some(&["DOOR", "GATE", "TRAPDOOR", "USERDEFINED", "NOTDEFINED"]),
        (false, "IFCWINDOWTYPE") => Some(&[
            "WINDOW",
            "SKYLIGHT",
            "LIGHTDOME",
            "USERDEFINED",
            "NOTDEFINED",
        ]),
        _ => None,
    }
}
