//! Bounded read-only native settings and TextDot inventory. This is not a
//! writable document schema or a claim of complete annotation geometry.
use super::standard_user_strings::{self as strings, Collector, Native3dmUserStringOwner as Owner};
use super::*;
use serde::Serialize;
const LIMIT: usize = 200_000;
pub(super) const UUID_TEXT_DOT: [u8; 16] = [
    0x02, 0x83, 0x19, 0x74, 0xf4, 0xcd, 0x95, 0x4f, 0x96, 0x09, 0x6d, 0x68, 0x4f, 0x22, 0xab, 0x37,
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Native3dmUnitSettings {
    pub version: u32,
    pub unit_system: u32,
    pub metres_per_unit: f64,
    pub absolute_tolerance_native: f64,
    pub angle_tolerance_radians: f64,
    pub relative_tolerance: f64,
    pub distance_display_mode: Option<u32>,
    pub distance_display_precision: Option<u32>,
}
pub(super) fn utf16(r: &mut Read<'_>) -> R<String> {
    let n = r.u32()? as usize;
    if n == 0 {
        return Ok(String::new());
    }
    if n > 65536 {
        return Err(unsupported("native metadata string budget"));
    }
    let units: Vec<u16> = r
        .take(n * 2)?
        .chunks_exact(2)
        .map(|v| u16::from_le_bytes([v[0], v[1]]))
        .collect();
    if units.last() != Some(&0) || units[..n - 1].contains(&0) {
        return Err(bad("invalid native metadata string terminator"));
    }
    String::from_utf16(&units[..n - 1]).map_err(|_| bad("invalid native metadata UTF16"))
}
pub(super) fn decode_unit_settings(c: Chunk<'_>) -> R<Native3dmUnitSettings> {
    c.check(&[c.data])?;
    let mut r = Read(c.data);
    let version = r.u32()?;
    if !(100..=102).contains(&version) {
        return Err(unsupported("units record version"));
    }
    let unit_system = r.u32()?;
    let metres_per_unit = brep_import::unit_scale(unit_system)?;
    let absolute_tolerance_native = r.f64()?;
    let angle_tolerance_radians = r.f64()?;
    let relative_tolerance = r.f64()?;
    if absolute_tolerance_native <= 0.
        || angle_tolerance_radians <= 0.
        || angle_tolerance_radians > std::f64::consts::PI
        || relative_tolerance <= 0.
        || relative_tolerance >= 1.
    {
        return Err(bad("invalid native tolerance"));
    }
    let (distance_display_mode, distance_display_precision) = if version >= 101 {
        let m = r.u32()?;
        let p = r.u32()?;
        if m > 3 || p > 20 {
            return Err(unsupported("unsupported native distance display setting"));
        }
        (Some(m), Some(p))
    } else {
        (None, None)
    };
    if version == 102 {
        if r.f64()?.to_bits() != metres_per_unit.to_bits() {
            return Err(bad("native length enum and explicit scale disagree"));
        }
        if !utf16(&mut r)?.is_empty() {
            return Err(unsupported("custom name on standard length units"));
        }
    }
    r.done()?;
    Ok(Native3dmUnitSettings {
        version,
        unit_system,
        metres_per_unit,
        absolute_tolerance_native,
        angle_tolerance_radians,
        relative_tolerance,
        distance_display_mode,
        distance_display_precision,
    })
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Native3dmTextDot {
    pub id: [u8; 16],
    pub layer_index: i32,
    pub attributes: Native3dmAttributes,
    pub archive_point: Vec3,
    pub point_m: Vec3,
    pub primary: String,
    pub secondary: String,
    pub font_face: String,
    pub height_points: i32,
    pub display_flags: u32,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Native3dmMetadataOmission {
    pub table_type: u32,
    pub record_type: u32,
    /// Body bytes after the wide header; long records include their source CRC.
    /// Short records have no body: their inline value is not a byte count.
    pub byte_length: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_value: Option<u64>,
    pub object_id: Option<[u8; 16]>,
    pub class_id: Option<[u8; 16]>,
    pub object_kind: Option<u64>,
    pub reason: String,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Native3dmMetadataInventory {
    pub archive_version: u32,
    pub units: Native3dmUnitSettings,
    pub layers: Vec<Native3dmLayer>,
    pub text_dots: Vec<Native3dmTextDot>,
    pub object_records: usize,
    pub omitted_records: Vec<Native3dmMetadataOmission>,
}
pub(super) fn decode_text_dot(
    data: Chunk<'_>,
    scale: f64,
    id: [u8; 16],
    layer_index: i32,
    attributes: Native3dmAttributes,
) -> R<Native3dmTextDot> {
    data.check(&[data.data])?;
    let mut r = Read(data.data);
    let v = r.byte()?;
    if !matches!(v, 0x10 | 0x11) {
        return Err(unsupported("TextDot record version"));
    }
    let archive_point = Vec3::new(r.f64()?, r.f64()?, r.f64()?);
    let point_m = archive_point * scale;
    if ![point_m.x, point_m.y, point_m.z]
        .iter()
        .all(|v| v.is_finite())
    {
        return Err(bad("TextDot coordinate conversion overflow"));
    }
    let height_points = r.i32()?;
    if height_points <= 0 {
        return Err(bad("invalid TextDot height"));
    }
    let primary = utf16(&mut r)?;
    let font_face = utf16(&mut r)?;
    let display_flags = r.u32()?;
    if display_flags & !15 != 0 {
        return Err(unsupported("TextDot display flag"));
    }
    let secondary = if v == 0x11 {
        utf16(&mut r)?
    } else {
        String::new()
    };
    r.done()?;
    Ok(Native3dmTextDot {
        id,
        layer_index,
        attributes,
        archive_point,
        point_m,
        primary,
        secondary,
        font_face,
        height_points,
        display_flags,
    })
}
// This checks only the admitted owner payload profiles. It does not
// turn a metadata record into geometry or alter the strict import lane.
fn validate_user_string_owner(
    class_id: [u8; 16],
    kind: u64,
    data: Chunk<'_>,
    id: [u8; 16],
    layer_index: i32,
    attrs: &Native3dmAttributes,
) -> R<()> {
    const LINE: [u8; 16] = [
        0xdb, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
    ];
    const EXTRUSION: [u8; 16] = [
        0x75, 0x31, 0xf5, 0x36, 0xb8, 0x72, 0x47, 0x4d, 0xbf, 0x1f, 0xb4, 0xe6, 0xfc, 0x24, 0xf4,
        0xb9,
    ];
    match (class_id, kind) {
        (LINE, 4) => data.check(&[data.data]),
        (UUID_POLYLINE, 4) => verify_user_string_polyline(data, 3),
        (UUID_SURFACE, 8) => geom(class_id, data, kind).map(|_| ()),
        (UUID_TEXT_DOT, 8192) => {
            decode_text_dot(data, 1.0, id, layer_index, attrs.clone()).map(|_| ())
        }
        (EXTRUSION, 1073741824) => verify_user_string_extrusion(data),
        _ => Err(unsupported(
            "unverified standard user string geometry owner class",
        )),
    }
}

const UUID_POLYLINE: [u8; 16] = [
    0xe6, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
];

fn verify_user_string_polyline(data: Chunk<'_>, dimension: i32) -> R<()> {
    read_user_string_polyline(data, dimension, None)
}

fn read_user_string_polyline(
    data: Chunk<'_>,
    dimension: i32,
    mut collected: Option<&mut ExtrusionProfile>,
) -> R<()> {
    data.check(&[data.data])?;
    let mut r = Read(data.data);
    if r.byte()? != 0x10 {
        return Err(unsupported(
            "standard user string PolylineCurve owner version",
        ));
    }
    let n = r.u32()? as usize;
    let min = if dimension == 2 { 4 } else { 2 };
    if !(min..=MAX_CVS).contains(&n) || n > r.0.len() / 24 {
        return Err(bad("standard user string PolylineCurve owner point count"));
    }
    if collected.is_some() && n > 257 {
        return Err(unsupported("raw Extrusion profile point budget"));
    }
    let mut first = [0.0; 3];
    let mut last = [0.0; 3];
    for i in 0..n {
        let pt = [r.f64()?, r.f64()?, r.f64()?];
        if dimension == 2 && (pt[2] != 0.0 || i > 0 && pt == last) {
            return Err(unsupported("unsupported planar Extrusion profile point"));
        }
        if i == 0 {
            first = pt;
        }
        if let Some(profile) = collected.as_deref_mut() {
            profile.points.push([pt[0], pt[1]]);
        }
        last = pt;
    }
    if dimension == 2 && first != last {
        return Err(unsupported("open Extrusion profile"));
    }
    if r.u32()? as usize != n {
        return Err(bad(
            "standard user string PolylineCurve owner parameter count",
        ));
    }
    let mut last = f64::NEG_INFINITY;
    for _ in 0..n {
        let t = r.f64()?;
        if t <= last {
            return Err(bad(
                "standard user string PolylineCurve owner parameter order",
            ));
        }
        if let Some(profile) = collected.as_deref_mut() {
            profile.parameters.push(t);
        }
        last = t;
    }
    if r.i32()? != dimension {
        return Err(unsupported(
            "standard user string PolylineCurve owner dimension",
        ));
    }
    r.done()
}

/// Only the documented Extrusion 1.3 carrier with one certified profile wire
/// format and an empty mesh cache is inspected. This validates framing and the
/// bounded carrier fields, not a closed solid, B-Rep or profile simplicity.
fn verify_user_string_extrusion(data: Chunk<'_>) -> R<()> {
    decode_archive_extrusion(data, None).map(|_| ())
}

#[derive(Default)]
pub(super) struct ExtrusionProfile {
    pub(super) points: Vec<[f64; 2]>,
    pub(super) parameters: Vec<f64>,
}

pub(super) struct ExtrusionCarrier {
    pub(super) path: [[f64; 3]; 2],
    pub(super) path_fraction: [f64; 2],
    pub(super) up: [f64; 3],
    pub(super) path_domain: [f64; 2],
    pub(super) transposed: bool,
}

pub(super) fn decode_archive_extrusion(
    data: Chunk<'_>,
    collected: Option<&mut ExtrusionProfile>,
) -> R<ExtrusionCarrier> {
    // McNeel OpenNURBS opennurbs_beam.cpp: ON_Extrusion::{Write,Read}
    // and opennurbs_mesh.cpp: ON_MeshCache::Write.
    const ANONYMOUS: u32 = 0x40008000;
    data.check(&[])?; // CLASS_DATA contains only the nested payload.
    let mut r = Read(data.data);
    let extrusion = r.expect(ANONYMOUS)?;
    r.done()?;
    let mut er = Read(extrusion.data);
    if (er.i32()?, er.i32()?) != (1, 3) {
        return Err(unsupported("standard user string Extrusion owner version"));
    }
    let profile = er.expect(CLASS)?;
    let mut pr = Read(profile.data);
    let id = pr.expect(0x2fffb)?;
    id.check(&[id.data])?;
    if id.data != &UUID_POLYLINE[..] {
        return Err(unsupported("unverified Extrusion profile class"));
    }
    read_user_string_polyline(pr.expect(CLASS_DATA)?, 2, collected)?;
    pr.end(0x80027fff)?; // No nested profile extensions.
    let start = extrusion.data.len() - er.0.len();
    let point = |r: &mut Read<'_>| -> R<[f64; 3]> { Ok([r.f64()?, r.f64()?, r.f64()?]) };
    let p0 = point(&mut er)?;
    let p1 = point(&mut er)?;
    let t0 = er.f64()?;
    let t1 = er.f64()?;
    let up = point(&mut er)?;
    let miter = (er.byte()?, er.byte()?);
    let normal0 = point(&mut er)?;
    let normal1 = point(&mut er)?;
    let domain0 = er.f64()?;
    let domain1 = er.f64()?;
    let transposed = er.byte()?;
    let profile_count = er.i32()?;
    let caps = (er.byte()?, er.byte()?);
    if p0 == p1 || up == [0.0; 3] || !(0.0 <= t0 && t0 < t1 && t1 <= 1.0) || domain0 >= domain1 {
        return Err(bad("invalid Extrusion owner path fields"));
    }
    if miter != (0, 0)
        || normal0 != [0.0; 3]
        || normal1 != [0.0; 3]
        || transposed > 1
        || profile_count != 1
        || caps != (1, 1)
    {
        return Err(unsupported(
            "unverified Extrusion owner flags or profile count",
        ));
    }
    let end = extrusion.data.len() - er.0.len();
    let cache = er.expect(ANONYMOUS)?;
    er.done()?;
    extrusion.check(&[&extrusion.data[..8], &extrusion.data[start..end]])?;
    cache.check(&[cache.data])?;
    let mut cr = Read(cache.data);
    if (cr.i32()?, cr.i32()?, cr.byte()?) != (1, 0, 0) {
        return Err(unsupported(
            "unverified or nonempty Extrusion owner mesh cache",
        ));
    }
    cr.done()?;
    Ok(ExtrusionCarrier {
        path: [p0, p1],
        path_fraction: [t0, t1],
        up,
        path_domain: [domain0, domain1],
        transposed: transposed == 1,
    })
}

fn omitted(table_type: u32, row: &Chunk<'_>, reason: &str) -> Native3dmMetadataOmission {
    let short_value = (row.tag & 0x8000_0000 != 0).then_some(row.value);
    Native3dmMetadataOmission {
        table_type,
        record_type: row.tag,
        byte_length: if short_value.is_some() { 0 } else { row.value },
        short_value,
        object_id: None,
        class_id: None,
        object_kind: None,
        reason: reason.into(),
    }
}

/// Read the fully framed archive, validate standard unit data and source
/// identities, and decode only strict known TextDots. Every unexamined
/// object/setting/table record is explicitly inventoried; no geometry is
/// promoted or checkpoint created by this read-only route.
pub fn read_native_3dm_metadata(bytes: &[u8]) -> R<Native3dmMetadataInventory> {
    read_profile(bytes, None)
}

pub(super) fn read_profile(
    bytes: &[u8],
    mut strings: Option<&mut Collector>,
) -> R<Native3dmMetadataInventory> {
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(unsupported("metadata byte budget"));
    }
    let mut p = Read(bytes);
    let header = p.take(32)?;
    if !header.starts_with(b"3D Geometry File Format ") {
        return Err(bad("invalid native archive header"));
    }
    let version = match std::str::from_utf8(&header[24..])
        .map_err(|_| bad("invalid native archive version"))?
        .trim_start_matches(' ')
    {
        "50" => 50,
        "60" => 60,
        "70" => 70,
        "80" => 80,
        _ => return Err(unsupported("native archive version")),
    };
    if strings.is_some() && !matches!(version, 70 | 80) {
        return Err(unsupported("standard user string archive version"));
    }
    p.expect(1)?;
    let mut unit: Option<Native3dmUnitSettings> = None;
    let mut layers = Vec::new();
    let mut dots = Vec::new();
    let mut omissions = Vec::new();
    let mut ids = BTreeSet::new();
    let mut indexes = BTreeSet::new();
    let mut object_layers = Vec::new();
    let mut tables = BTreeSet::new();
    let mut count = 0;
    loop {
        let c = p.chunk()?;
        if c.tag == 0x7fff {
            let mut eof = Read(c.data);
            if u64::from_le_bytes(eof.bytes()?) != bytes.len() as u64 {
                return Err(bad("native EOF size mismatch"));
            }
            eof.done()?;
            p.done()?;
            break;
        }
        if c.tag & 0xffff0000 != 0x10000000 {
            return Err(unsupported("unexpected native table"));
        }
        // Multiple plugin user tables are legal; other known core tables
        // must not be repeated. Unknown tables retain explicit inventory.
        if !tables.insert(c.tag) && c.tag != 0x10000017 {
            return Err(bad("duplicate native table"));
        }
        let mut body = Read(c.data);
        loop {
            let row = body.chunk()?;
            if row.tag == TABLE_END {
                if row.value != 0 {
                    return Err(bad("invalid native table terminator"));
                }
                body.done()?;
                break;
            }
            count += 1;
            if count > LIMIT {
                return Err(unsupported("metadata record budget"));
            }
            match (c.tag, row.tag) {
                (0x10000015, 0x20008031) => {
                    let decoded = decode_unit_settings(row)?;
                    if unit.replace(decoded).is_some() {
                        return Err(bad("duplicate native units"));
                    }
                }
                (0x10000011, 0x20008050) => {
                    let l = if let Some(dst) = strings.as_deref_mut() {
                        row.check(&[])?;
                        let mut outer = Read(row.data);
                        let cl = outer.expect(CLASS)?;
                        outer.done()?;
                        let mut r = Read(cl.data);
                        let cid = r.expect(0x2fffb)?;
                        cid.check(&[cid.data])?;
                        let class_id = cid
                            .data
                            .try_into()
                            .map_err(|_| bad("invalid layer class UUID"))?;
                        let data = r.expect(CLASS_DATA)?;
                        let ud = strings::class_tail(&mut r)?;
                        let l = decode_layer_class(class_id, data)?;
                        if let Some(ud) = ud {
                            dst.record(Owner::Layer, l.id, class_id, ud, version)?;
                        }
                        l
                    } else {
                        layer(row)?
                    };
                    if l.id == [0; 16] || !ids.insert(l.id) || !indexes.insert(l.index) {
                        return Err(bad("duplicate/missing layer identity"));
                    }
                    layers.push(l);
                }
                (0x10000013, 0x20008070) => {
                    row.check(&[])?;
                    let mut r = Read(row.data);
                    let kind = r.expect(0x82000071)?.value;
                    let cl = r.expect(CLASS)?;
                    let mut cr = Read(cl.data);
                    let uuid = cr.expect(0x2fffb)?;
                    uuid.check(&[uuid.data])?;
                    let class_id = uuid
                        .data
                        .try_into()
                        .map_err(|_| bad("invalid object class UUID"))?;
                    let data = cr.expect(CLASS_DATA)?;
                    let mut extension = false;
                    let geometry_ud = if strings.is_some() {
                        let ud = strings::class_tail(&mut cr)?;
                        extension = ud.is_some();
                        ud
                    } else {
                        loop {
                            let x = cr.chunk()?;
                            if x.tag == 0x80027fff {
                                if x.value != 0 {
                                    return Err(bad("bad class terminator"));
                                }
                                cr.done()?;
                                break;
                            }
                            extension = true;
                        }
                        None
                    };
                    let attr = r.expect(0x02008072)?;
                    attr.check(&[attr.data])?;
                    let mut a = Read(attr.data);
                    if a.byte()? >> 4 != 2 {
                        return Err(unsupported("object identity attribute version"));
                    }
                    let id = a.bytes()?;
                    if id == [0; 16] || !ids.insert(id) {
                        return Err(bad("duplicate/missing native object identity"));
                    }
                    let layer_index = a.i32()?;
                    object_layers.push(layer_index);
                    let attrs = document_metadata::attributes(&mut a).and_then(|v| {
                        a.done()?;
                        Ok(v)
                    });
                    // Explicitly inventory unrecognised object extensions.
                    let mut attrs_ud = None;
                    loop {
                        let x = r.chunk()?;
                        if x.tag == 0x8200007f {
                            if x.value != 0 {
                                return Err(bad("bad object terminator"));
                            }
                            r.done()?;
                            break;
                        }
                        if strings.is_some() {
                            if x.tag != strings::ATTR_DATA || attrs_ud.is_some() {
                                return Err(unsupported(
                                    "unknown or repeated object attribute extension",
                                ));
                            }
                            attrs_ud = Some(strings::attributes_chunk(x)?);
                        }
                        extension = true;
                    }
                    if let Some(dst) = strings.as_deref_mut() {
                        if geometry_ud.is_some() || attrs_ud.is_some() {
                            let attrs = attrs.as_ref().map_err(|_| {
                                unsupported("unverified standard user string object attributes")
                            })?;
                            // Borrow the same read-only framed bytes; the dedicated
                            // owner check must not consume the ordinary metadata view.
                            let owner_data = Chunk {
                                tag: data.tag,
                                value: data.value,
                                data: data.data,
                                crc: data.crc,
                            };
                            validate_user_string_owner(
                                class_id,
                                kind,
                                owner_data,
                                id,
                                layer_index,
                                attrs,
                            )?;
                        }
                        if let Some(ud) = geometry_ud {
                            dst.record(Owner::Geometry, id, class_id, ud, version)?;
                        }
                        if let Some(ud) = attrs_ud {
                            dst.record(Owner::ObjectAttributes, id, class_id, ud, version)?;
                        }
                    }
                    if class_id == UUID_TEXT_DOT && kind == 8192 && !extension {
                        let attributes = attrs?;
                        let u = unit
                            .as_ref()
                            .ok_or_else(|| bad("units missing before object"))?;
                        dots.push(decode_text_dot(
                            data,
                            u.metres_per_unit,
                            id,
                            layer_index,
                            attributes,
                        )?);
                    } else {
                        let mut o = omitted(
                            c.tag,
                            &row,
                            if class_id == UUID_TEXT_DOT {
                                "TextDot extension not certified"
                            } else if kind == 65536 {
                                "Hatch pattern/boundary not decoded"
                            } else {
                                "object geometry not examined by metadata profile"
                            },
                        );
                        o.object_id = Some(id);
                        o.class_id = Some(class_id);
                        o.object_kind = Some(kind);
                        omissions.push(o);
                    }
                }
                (0x10000011 | 0x10000013, _) => {
                    return Err(unsupported("unrecognized native layer/object record"))
                }
                _ => omissions.push(omitted(
                    c.tag,
                    &row,
                    "source record not decoded by metadata profile",
                )),
            }
        }
    }
    if ![0x10000011, 0x10000013, 0x10000015]
        .iter()
        .all(|t| tables.contains(t))
    {
        return Err(bad("required native table missing"));
    }
    if object_layers.iter().any(|i| !indexes.contains(i)) {
        return Err(bad("object references unknown layer"));
    }
    validate_layer_hierarchy(&layers)?;
    Ok(Native3dmMetadataInventory {
        archive_version: version,
        units: unit.ok_or_else(|| bad("missing archive units"))?,
        layers,
        text_dots: dots,
        object_records: object_layers.len(),
        omitted_records: omissions,
    })
}

#[cfg(test)]
mod j2_tests {
    use super::*;
    #[test]
    fn independently_authored_v7_v8_textdot_units_and_explicit_hatch_omission() {
        for (bytes, version, scale) in [
            (
                &include_bytes!("j2_fixtures/rhino-m-v7-dirty.3dm")[..],
                70,
                1.,
            ),
            (
                &include_bytes!("j2_fixtures/rhino-mm-v7-dirty.3dm")[..],
                70,
                0.001,
            ),
            (
                &include_bytes!("j2_fixtures/rhino-m-v8-dirty.3dm")[..],
                80,
                1.,
            ),
            (
                &include_bytes!("j2_fixtures/rhino-mm-v8-dirty.3dm")[..],
                80,
                0.001,
            ),
        ] {
            let r = read_native_3dm_metadata(bytes).unwrap();
            assert_eq!(r.archive_version, version);
            assert_eq!(r.units.metres_per_unit, scale);
            assert_eq!(r.text_dots.len(), 1);
            let d = &r.text_dots[0];
            assert_eq!(d.primary, "主注记");
            assert_eq!(d.secondary, "Second");
            assert_eq!(d.height_points, 16);
            assert_eq!(d.font_face, "Arial");
            assert!(r
                .omitted_records
                .iter()
                .any(|x| x.object_kind == Some(65536)));
            // Fixed independent V7/V8 archives record a positive integer producer
            // version inline in a short record, not a gigabyte-sized body.
            let marker = r
                .omitted_records
                .iter()
                .find(|x| x.table_type == 0x10000014 && x.record_type == 0xa0000026)
                .unwrap();
            assert_eq!(marker.byte_length, 0);
            assert_eq!(marker.short_value, Some(2450037360));
            assert!(r.omitted_records.iter().any(|x| x.table_type == 0x10000014
                && x.byte_length == 81
                && x.short_value.is_none()));
            assert!(read_native_3dm(bytes).is_err()); // annotations still not editable curves
        }
    }
    #[test]
    fn mismatched_explicit_unit_and_invalid_tolerances_refuse() {
        let source = include_bytes!("j2_fixtures/rhino-m-v7-dirty.3dm");
        let mut p = Read(&source[32..]);
        p.expect(1).unwrap();
        let settings = loop {
            let c = p.chunk().unwrap();
            if c.tag == 0x10000015 {
                break c;
            }
        };
        let mut r = Read(settings.data);
        let u = loop {
            let x = r.chunk().unwrap();
            if x.tag == 0x20008031 {
                break x;
            }
        };
        let off = u.data.as_ptr() as usize - source.as_ptr() as usize;
        let end = off + u.data.len();
        for (field, value) in [(40, 1.001f64), (8, 0.), (16, 4.), (24, 1.)] {
            let mut bytes = source.to_vec();
            bytes[off + field..off + field + 8].copy_from_slice(&value.to_le_bytes());
            let crc = crc32(&[&bytes[off..end]]);
            bytes[end..end + 4].copy_from_slice(&crc.to_le_bytes());
            assert!(read_native_3dm_metadata(&bytes).is_err());
            assert!(read_native_3dm(&bytes).is_err());
        }
    }
}
