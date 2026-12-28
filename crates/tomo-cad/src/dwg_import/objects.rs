//! DWG object & entity decoders (ODA Open Design Specification §20).
//! Decodes layers, blocks, inserts/minserts, lines, lwpolylines, 2D/3D polylines,
//! arcs, circles, ellipses, splines (control & fit points), points, 3dfaces, solids,
//! text, attrib, mtext, hatches (solid & pattern, polyline & edge loops), and groups.
//! Unknown/proxy objects (e.g. TianZheng) are skipped with non-fatal summary warnings.

use std::collections::HashMap;

use super::bits::{ocs_to_wcs, split_object_record, BitReader, DwgRelease};
use super::sections::DwgClassInfo;
use crate::aci::aci_to_rgb;
use crate::dxf_import::{strip_mtext_formatting, tessellate_bulge_segment};
use crate::model::{CadBlock, CadEntity, CadGroup, CadInsertArray, CadLayer};

/// Reversible escaped bytes from an unknown/invalid legacy codepage are not
/// MTEXT line breaks. Preserve the source string when its encoding is unresolved.
pub(super) fn dwg_display_text(text: &str) -> String {
    if text.contains("\\X+") {
        text.to_owned()
    } else {
        strip_mtext_formatting(text)
    }
}

// Built-in DWG object type numbers (ODA §20).
const OT_TEXT: u16 = 1;
const OT_ATTRIB: u16 = 2;
const OT_BLOCK: u16 = 4;
const OT_INSERT: u16 = 7;
const OT_MINSERT: u16 = 8;
const OT_VERTEX_2D: u16 = 10;
const OT_VERTEX_3D: u16 = 11;
const OT_POLYLINE_2D: u16 = 15;
const OT_POLYLINE_3D: u16 = 16;
const OT_ARC: u16 = 17;
const OT_CIRCLE: u16 = 18;
const OT_LINE: u16 = 19;
const OT_DIM_ORDINATE: u16 = 20;
const OT_DIM_LINEAR: u16 = 21;
const OT_DIM_ALIGNED: u16 = 22;
const OT_DIM_ANG3PT: u16 = 23;
const OT_DIM_ANG2LN: u16 = 24;
const OT_DIM_RADIUS: u16 = 25;
const OT_DIM_DIAMETER: u16 = 26;
const OT_POINT: u16 = 27;
const OT_3DFACE: u16 = 28;
const OT_SOLID: u16 = 31;
const OT_TRACE: u16 = 32;
const OT_ELLIPSE: u16 = 35;
const OT_SPLINE: u16 = 36;
const OT_DICTIONARY: u16 = 42;
const OT_MTEXT: u16 = 44;
const OT_BLOCK_HEADER: u16 = 49;
const OT_LAYER: u16 = 51;
const OT_GROUP: u16 = 72;
const OT_LWPOLYLINE: u16 = 77;
const OT_HATCH: u16 = 78;
// Synthetic internal codes for supported TianZheng (`TCH_*`) custom entities.
const OT_TCH_TEXT: u16 = 0xf001;
const OT_TCH_MTEXT: u16 = 0xf002;
const OT_TCH_ELEVATION: u16 = 0xf003;
const OT_TCH_COORD: u16 = 0xf004;

/// Built-in DWG object types that are graphical entities we do not currently decode.
/// Non-graphical table/metadata/control records (XRECORD, APPID, STYLE, SEQEND, etc.)
/// are silently ignored instead of inflating the unsupported-entity warning.
#[inline]
fn is_graphical_builtin(ot: u16) -> bool {
    // 37=REGION, 38=3DSOLID, 39=BODY, 40=RAY, 41=XLINE, 45=LEADER,
    // 46=TOLERANCE, 47=MLINE, 74=IMAGE, 76=WIPEOUT
    matches!(ot, 37 | 38 | 39 | 40 | 41 | 45 | 46 | 47 | 74 | 76)
}

struct TdbBase {
    scale: f64,
    angle_rad: f64,
}

/// Read the shared TianZheng `TDbEntity` header that follows `read_common_entity`.
fn read_tdb_base(
    release: DwgRelease,
    r: &mut BitReader<'_>,
    strings: Option<&mut BitReader<'_>>,
) -> Result<TdbBase, &'static str> {
    let mut strings = strings;
    let td_ver = r.rc()?;
    if td_ver == 0 || td_ver > 20 {
        return Err("invalid TDbEntity version");
    }
    let scale = r.bd()?;
    if !scale.is_finite() || scale <= 0.0 || scale > 1_000_000.0 {
        return Err("invalid TDbEntity scale");
    }
    let angle_rad = r.bd()?;
    if !angle_rad.is_finite() {
        return Err("invalid TDbEntity angle");
    }
    let _flags = r.rc()?;
    let prop_count = r.bs()? as usize;
    if prop_count > 64 {
        return Err("invalid TDbEntity property count");
    }
    for _ in 0..prop_count {
        let _pname = r.read_text(release, strings.as_deref_mut())?;
        let ptype = r.bs()?;
        if ptype == 0 {
            let _ = r.b()?;
        } else {
            let _ = r.bs()?;
        }
    }
    let _sub_ver = r.rc()?;
    Ok(TdbBase { scale, angle_rad })
}

#[inline]
fn valid_tch_coord(p: [f64; 2]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[0].abs() < 1e12 && p[1].abs() < 1e12
}

#[inline]
fn valid_tch_coord3(p: [f64; 3]) -> bool {
    p.iter().all(|v| v.is_finite() && v.abs() < 1e12)
}

#[inline]
fn valid_tch_height(paper_h: f64) -> bool {
    paper_h.is_finite() && paper_h > 0.0 && paper_h <= 10_000.0
}

const BULGE_SEGMENTS: usize = 16;

struct EntityCommon {
    self_handle: u64,
    entmode: u8, // 0 = owned (block/seq), 1 = paper space, 2 = model space
    aci: Option<i32>,
    owner_handle: Option<u64>,
    layer_handle: u64,
}

/// Skip optional EED (extended entity data) entries attached to objects/entities.
fn skip_eed(r: &mut BitReader<'_>) -> Result<(), &'static str> {
    loop {
        let len = r.bs()?;
        if len == 0 {
            break;
        }
        let _app_handle = r.handle()?;
        let _bytes = r.read_vec(len as usize)?;
    }
    Ok(())
}

/// Read common non-entity object header. Returns `(self_handle, num_reactors, has_xdic)`.
fn read_common_object(
    release: DwgRelease,
    r: &mut BitReader<'_>,
) -> Result<(u64, u32, bool), &'static str> {
    let (_, self_handle) = r.handle()?;
    skip_eed(r)?;
    let num_reactors = r.bl()?;
    let xdic_missing = if release.is_r2004_plus() {
        r.b()?
    } else {
        false
    };
    if release.is_r2013_plus() {
        let _has_ds = r.b()?;
    }
    Ok((self_handle, num_reactors, !xdic_missing))
}

/// Read common entity header + handle prefix.
fn read_common_entity(
    release: DwgRelease,
    r: &mut BitReader<'_>,
    h: &mut BitReader<'_>,
    strings: Option<&mut BitReader<'_>>,
) -> Result<EntityCommon, &'static str> {
    let (_, self_handle) = r.handle()?;
    skip_eed(r)?;
    let has_graphics = r.b()?;
    if has_graphics {
        let gsize = if release.is_r2010_plus() {
            r.bll()? as usize
        } else {
            r.rl()? as usize
        };
        if gsize > 0 {
            let skip_bits = gsize.saturating_mul(8);
            if skip_bits > r.remaining() {
                return Err("truncated entity graphics preview");
            }
            r.bit += skip_bits;
        }
    }
    let entmode = r.bb()?;
    let num_reactors = r.bl()?;
    let xdic_missing = if release.is_r2004_plus() {
        r.b()?
    } else {
        false
    };
    if release.is_r2013_plus() {
        let _has_ds = r.b()?;
    }
    let no_links = if !release.is_r2004_plus() {
        r.b()?
    } else {
        true
    };
    let (aci, has_color_handle) = if release.is_r2004_plus() {
        r.enc(release, strings)?
    } else {
        (r.cmc(release, strings)?, false)
    };
    let _ltscale = r.bd()?;
    let lt_flags = r.bb()?;
    let ps_flags = r.bb()?;
    let mat_flags = if release.is_r2007_or_later() {
        r.bb()?
    } else {
        0
    };
    if release.is_r2007_or_later() {
        let _shadow = r.rc()?;
    }
    let (has_full_vs, has_face_vs, has_edge_vs) = if release.is_r2010_plus() {
        (r.b()?, r.b()?, r.b()?)
    } else {
        (false, false, false)
    };
    let _invis = r.bs()?;
    let _lweight = r.rc()?;

    // Read entity handles: optional owner, reactors, optional xdic, optional prev/next, layer.
    let owner_handle = if entmode == 0 {
        h.resolve_handle(self_handle).ok().map(|(_, v)| v)
    } else {
        None
    };
    for _ in 0..num_reactors.min(1024) {
        let _ = h.handle();
    }
    if !xdic_missing && h.remaining() >= 8 {
        let _ = h.handle();
    }
    if !release.is_r2004_plus() && !no_links {
        let _ = h.handle(); // prev
        let _ = h.handle(); // next
    }
    let layer_handle = h
        .resolve_handle(self_handle)
        .map(|(_, v)| v)
        .unwrap_or(0);
    // Skip conditional style handles so entity-specific handles (e.g. INSERT block_header) align.
    if has_color_handle && h.remaining() >= 8 {
        let _ = h.handle();
    }
    if lt_flags == 3 && h.remaining() >= 8 {
        let _ = h.handle();
    }
    if ps_flags == 3 && h.remaining() >= 8 {
        let _ = h.handle();
    }
    if mat_flags == 3 && h.remaining() >= 8 {
        let _ = h.handle();
    }
    if has_full_vs && h.remaining() >= 8 {
        let _ = h.handle();
    }
    if has_face_vs && h.remaining() >= 8 {
        let _ = h.handle();
    }
    if has_edge_vs && h.remaining() >= 8 {
        let _ = h.handle();
    }

    Ok(EntityCommon {
        self_handle,
        entmode,
        aci,
        owner_handle,
        layer_handle,
    })
}

fn tessellate_2d_bulges(pts: &[[f64; 2]], bulges: &[f64], z: f64, closed: bool) -> Vec<[f64; 3]> {
    if pts.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(pts.len());
    out.push([pts[0][0], pts[0][1], z]);
    let n = pts.len();
    for i in 0..n.saturating_sub(1) {
        let b = bulges.get(i).copied().unwrap_or(0.0);
        if b.abs() < 1e-9 {
            out.push([pts[i + 1][0], pts[i + 1][1], z]);
        } else {
            out.extend(tessellate_bulge_segment(
                pts[i],
                pts[i + 1],
                b,
                z,
                BULGE_SEGMENTS,
            ));
        }
    }
    if closed && n > 1 {
        let b = bulges.get(n - 1).copied().unwrap_or(0.0);
        if b.abs() >= 1e-9 {
            let mut seg = tessellate_bulge_segment(pts[n - 1], pts[0], b, z, BULGE_SEGMENTS);
            if seg.last() == out.first() {
                seg.pop();
            }
            out.extend(seg);
        }
    }
    out
}

fn sample_arc_2d(
    center: [f64; 2],
    radius: f64,
    start_rad: f64,
    end_rad: f64,
    ccw: bool,
    z: f64,
    segments: usize,
) -> Vec<[f64; 3]> {
    let mut sweep = if ccw {
        end_rad - start_rad
    } else {
        start_rad - end_rad
    };
    while sweep <= 0.0 {
        sweep += std::f64::consts::TAU;
    }
    let sign = if ccw { 1.0 } else { -1.0 };
    (0..=segments)
        .map(|k| {
            let a = start_rad + sign * sweep * k as f64 / segments as f64;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin(), z]
        })
        .collect()
}

fn decode_layer(
    release: DwgRelease,
    r: &mut BitReader<'_>,
    strings: Option<&mut BitReader<'_>>,
) -> Result<(u64, CadLayer), &'static str> {
    let (handle, _, _) = read_common_object(release, r)?;
    let mut strings = strings;
    let name;
    let flags;
    let aci_raw;
    if release.is_r2007_or_later() {
        let _xref_index = r.bs()?;
        flags = r.bs()?;
        aci_raw = r.cmc(release, strings.as_deref_mut())?.unwrap_or(7);
        name = r.read_text(release, strings.as_deref_mut())?;
    } else {
        name = r.read_text(release, strings.as_deref_mut())?;
        let _flag64 = r.b()?;
        let _xref_index = r.bs()?;
        let _xref_dep = r.b()?;
        flags = r.bs()?;
        aci_raw = if release.is_r2004_plus() {
            r.cmc(release, strings.as_deref_mut())?.unwrap_or(7)
        } else {
            r.bs()? as i16 as i32
        };
    }
    let frozen = (flags & 0x01) != 0;
    // Bit 9 (0x0200) is part of the 5-bit lineweight field (default = 31 -> 0x3f0), NOT off!
    let visible = (flags & 0x02) == 0 && aci_raw >= 0;
    let locked = (flags & 0x08) != 0;
    let aci = if aci_raw == 0 { 7 } else { aci_raw.abs() };
    let rgb = aci_to_rgb(aci);
    let color_hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
    Ok((
        handle,
        CadLayer {
            name: if name.is_empty() {
                "0".to_string()
            } else {
                name
            },
            aci_color: aci,
            rgb,
            color_hex,
            visible,
            frozen,
            locked,
            linetype: "CONTINUOUS".to_string(),
            entity_count: 0,
        },
    ))
}

struct BlockHeaderInfo {
    handle: u64,
    name: String,
    flags: u16,
    base_point: [f64; 3],
    owned_handles: Vec<u64>,
}

fn decode_block_header(
    release: DwgRelease,
    r: &mut BitReader<'_>,
    h: &mut BitReader<'_>,
    strings: Option<&mut BitReader<'_>>,
) -> Result<BlockHeaderInfo, &'static str> {
    let (handle, num_reactors, has_xdic) = read_common_object(release, r)?;
    let mut strings = strings;
    let name;
    if release.is_r2007_or_later() {
        let _xref_index = r.bs()?;
        name = r.read_text(release, strings.as_deref_mut())?;
    } else {
        name = r.read_text(release, strings.as_deref_mut())?;
        let _flag64 = r.b()?;
        let _xref_index = r.bs()?;
        let _xref_dep = r.b()?;
    }
    let is_anon = r.b()?;
    let has_attrs = r.b()?;
    let is_xref = r.b()?;
    let is_xref_over = r.b()?;
    let is_loaded = r.b()?;
    let owned_count = if release.is_r2004_plus() {
        r.bl()? as usize
    } else {
        0
    };
    let base_point = r.bd3().unwrap_or([0.0, 0.0, 0.0]);
    let _xref_path = r.read_text(release, strings.as_deref_mut()).unwrap_or_default();

    let mut flags = 0u16;
    if is_anon {
        flags |= 1;
    }
    if has_attrs {
        flags |= 2;
    }
    if is_xref {
        flags |= 4;
    }
    if is_xref_over {
        flags |= 8;
    }
    if is_loaded {
        flags |= 32;
    }

    // Consume owner, reactors, xdic handles, then read owned entity handles.
    let _ = h.handle(); // owner (BLOCK_CONTROL)
    for _ in 0..num_reactors.min(1024) {
        let _ = h.handle();
    }
    if has_xdic && h.remaining() >= 8 {
        let _ = h.handle();
    }
    let mut owned_handles = Vec::new();
    if release.is_r2004_plus() {
        let _ = h.handle(); // block entity handle
        for _ in 0..owned_count.min(200_000) {
            if let Ok((_, eh)) = h.resolve_handle(handle) {
                if eh != 0 {
                    owned_handles.push(eh);
                }
            } else {
                break;
            }
        }
    }

    Ok(BlockHeaderInfo {
        handle,
        name,
        flags,
        base_point,
        owned_handles,
    })
}

struct GroupRecord {
    handle: u64,
    name: String,
    member_handles: Vec<u64>,
}

fn decode_group(
    release: DwgRelease,
    r: &mut BitReader<'_>,
    h: &mut BitReader<'_>,
    strings: Option<&mut BitReader<'_>>,
) -> Result<GroupRecord, &'static str> {
    let (handle, num_reactors, has_xdic) = read_common_object(release, r)?;
    let mut strings = strings;
    let desc = r.read_text(release, strings.as_deref_mut()).unwrap_or_default();
    let _unnamed = r.bs().unwrap_or(0);
    let _selectable = r.bs().unwrap_or(1);
    let count = r.bl().unwrap_or(0) as usize;

    let _ = h.handle(); // owner (ACAD_GROUP dictionary)
    for _ in 0..num_reactors.min(1024) {
        let _ = h.handle();
    }
    if has_xdic && h.remaining() >= 8 {
        let _ = h.handle();
    }
    let mut member_handles = Vec::with_capacity(count.min(65_536));
    for _ in 0..count.min(65_536) {
        if let Ok((_, mh)) = h.resolve_handle(handle) {
            if mh != 0 {
                member_handles.push(mh);
            }
        } else {
            break;
        }
    }
    Ok(GroupRecord {
        handle,
        name: desc,
        member_handles,
    })
}

fn decode_dictionary_names(
    release: DwgRelease,
    r: &mut BitReader<'_>,
    h: &mut BitReader<'_>,
    strings: Option<&mut BitReader<'_>>,
) -> HashMap<u64, String> {
    let mut names = HashMap::new();
    let Ok((handle, num_reactors, has_xdic)) = read_common_object(release, r) else {
        return names;
    };
    let mut strings = strings;
    let Ok(count) = r.bl() else { return names };
    if release.is_r2000_or_later() {
        let _ = r.bs(); // cloning flag
    }
    let _ = r.rc(); // hard_owner

    let mut keys = Vec::with_capacity((count as usize).min(4096));
    for _ in 0..(count as usize).min(4096) {
        if let Ok(k) = r.read_text(release, strings.as_deref_mut()) {
            keys.push(k);
        } else {
            break;
        }
    }
    let _ = h.handle(); // owner
    for _ in 0..num_reactors.min(1024) {
        let _ = h.handle();
    }
    if has_xdic && h.remaining() >= 8 {
        let _ = h.handle();
    }
    for k in keys {
        if let Ok((_, target)) = h.resolve_handle(handle) {
            if target != 0 && !k.is_empty() {
                names.insert(target, k);
            }
        } else {
            break;
        }
    }
    names
}

trait ReleaseExt {
    fn is_r2000_or_later(self) -> bool;
}
impl ReleaseExt for DwgRelease {
    fn is_r2000_or_later(self) -> bool {
        true
    }
}

fn decode_hatch(
    release: DwgRelease,
    r: &mut BitReader<'_>,
    strings: Option<&mut BitReader<'_>>,
) -> Result<(String, bool, Vec<Vec<[f64; 3]>>), &'static str> {
    let mut strings = strings;
    if release.is_r2004_plus() {
        // Per ODA §20.4.84: the gradient header fields are ALWAYS present in R2004+
        // even when is_gradient == 0.
        let _is_gradient = r.bl()?;
        let _reserved = r.bl()?;
        let _gradient_angle = r.bd()?;
        let _gradient_shift = r.bd()?;
        let _single_color = r.bl()?;
        let _gradient_tint = r.bd()?;
        let num_colors = r.bl()? as usize;
        for _ in 0..num_colors.min(64) {
            let _unknown_double = r.bd()?;
            let _color = r.cmc(release, strings.as_deref_mut())?;
        }
        let _gradient_name = r.read_text(release, strings.as_deref_mut()).unwrap_or_default();
    }

    let z = r.bd()?;
    let extrusion = r.bd3().unwrap_or([0.0, 0.0, 1.0]);
    let pattern_name = r
        .read_text(release, strings.as_deref_mut())
        .unwrap_or_else(|_| "SOLID".to_string());
    let solid = r.b()?;
    let _associative = r.b()?;
    let num_paths = r.bl()? as usize;

    let mut loops = Vec::new();
    for _ in 0..num_paths.min(4096) {
        let path_flags = r.bl()?;
        let is_polyline = (path_flags & 2) != 0;
        let mut loop_pts: Vec<[f64; 3]> = Vec::new();

        if is_polyline {
            let has_bulge = r.b()?;
            let is_closed = r.b()?;
            let num_pts = r.bl()? as usize;
            let mut verts = Vec::with_capacity(num_pts.min(65_536));
            let mut bulges = Vec::with_capacity(if has_bulge { num_pts.min(65_536) } else { 0 });
            for _ in 0..num_pts.min(65_536) {
                verts.push(r.rd2()?);
                if has_bulge {
                    bulges.push(r.bd()?);
                }
            }
            loop_pts = tessellate_2d_bulges(&verts, &bulges, z, is_closed);
        } else {
            let num_edges = r.bl()? as usize;
            for _ in 0..num_edges.min(65_536) {
                let edge_type = r.rc()?;
                match edge_type {
                    1 => {
                        // Line edge
                        let s = r.rd2()?;
                        let e = r.rd2()?;
                        if loop_pts.is_empty() {
                            loop_pts.push([s[0], s[1], z]);
                        }
                        loop_pts.push([e[0], e[1], z]);
                    }
                    2 => {
                        // Circular arc edge
                        let center = r.rd2()?;
                        let radius = r.bd()?;
                        let a0 = r.bd()?;
                        let a1 = r.bd()?;
                        let ccw = r.b()?;
                        let mut arc = sample_arc_2d(center, radius, a0, a1, ccw, z, 12);
                        if !loop_pts.is_empty() {
                            arc.remove(0);
                        }
                        loop_pts.extend(arc);
                    }
                    3 => {
                        // Elliptic arc edge
                        let center = r.rd2()?;
                        let major = r.rd2()?;
                        let ratio = r.bd()?;
                        let a0 = r.bd()?;
                        let a1 = r.bd()?;
                        let ccw = r.b()?;
                        let mut sweep = if ccw { a1 - a0 } else { a0 - a1 };
                        while sweep <= 0.0 {
                            sweep += std::f64::consts::TAU;
                        }
                        let sign = if ccw { 1.0 } else { -1.0 };
                        let perp = [-major[1] * ratio, major[0] * ratio];
                        let segs = 12usize;
                        for k in 0..=segs {
                            if k == 0 && !loop_pts.is_empty() {
                                continue;
                            }
                            let t = a0 + sign * sweep * k as f64 / segs as f64;
                            loop_pts.push([
                                center[0] + major[0] * t.cos() + perp[0] * t.sin(),
                                center[1] + major[1] * t.cos() + perp[1] * t.sin(),
                                z,
                            ]);
                        }
                    }
                    4 => {
                        // Spline edge
                        let _degree = r.bl()?;
                        let rational = r.b()?;
                        let _periodic = r.b()?;
                        let num_knots = r.bl()? as usize;
                        let num_ctrl = r.bl()? as usize;
                        for _ in 0..num_knots.min(16_384) {
                            let _ = r.bd()?;
                        }
                        for _ in 0..num_ctrl.min(16_384) {
                            let p = r.rd2()?;
                            if rational {
                                let _w = r.bd()?;
                            }
                            loop_pts.push([p[0], p[1], z]);
                        }
                        if release.is_r2010_plus() {
                            let num_fit = r.bl().unwrap_or(0) as usize;
                            for _ in 0..num_fit.min(16_384) {
                                let _ = r.rd2();
                            }
                            let _ = r.rd2();
                            let _ = r.rd2();
                        }
                    }
                    _ => break,
                }
            }
        }
        let _num_boundary_handles = r.bl().unwrap_or(0);

        if loop_pts.len() >= 2 {
            // Apply OCS -> WCS transform.
            let transformed: Vec<[f64; 3]> =
                loop_pts.into_iter().map(|p| ocs_to_wcs(p, extrusion)).collect();
            loops.push(transformed);
        }
    }

    Ok((pattern_name, solid, loops))
}

fn resolve_entity_kind(object_type: u16, classes: &HashMap<u16, DwgClassInfo>) -> Option<u16> {
    if object_type < 500 {
        return Some(object_type);
    }
    let info = classes.get(&object_type)?;
    match info.dxf_name.as_str() {
        "LWPOLYLINE" => Some(OT_LWPOLYLINE),
        "HATCH" => Some(OT_HATCH),
        "GROUP" => Some(OT_GROUP),
        "DICTIONARY" => Some(OT_DICTIONARY),
        "TCH_TEXT" => Some(OT_TCH_TEXT),
        "TCH_MTEXT" => Some(OT_TCH_MTEXT),
        "TCH_ELEVATION" => Some(OT_TCH_ELEVATION),
        "TCH_COORD" => Some(OT_TCH_COORD),
        "MULTILEADER" | "MLEADER" => None,
        _ => None,
    }
}

pub(crate) struct DecodedObjects {
    pub(crate) source_curves: Vec<super::DwgSourceCurveRow>,
    pub(crate) evidence: super::evidence::SourceGraph,
    pub(crate) layers: Vec<CadLayer>,
    pub(crate) blocks: HashMap<String, CadBlock>,
    pub(crate) entities: Vec<CadEntity>,
    pub(crate) groups: Vec<CadGroup>,
    pub(crate) warnings: Vec<String>,
}

struct PendingEntity {
    handle: u64,
    entmode: u8,
    owner_handle: Option<u64>,
    layer_handle: u64,
    entity: CadEntity,
    block_header_handle: Option<u64>,
}

/// Decode all indexed object records from unpacked DWG sections.
pub(crate) fn decode_all_objects(
    release: DwgRelease,
    classes: &HashMap<u16, DwgClassInfo>,
    handle_rows: &[(u64, usize)],
    objects: &[u8],
    collect_source_curves: bool,
    codepage: Option<u16>,
) -> DecodedObjects {
    let mut layer_map: HashMap<u64, CadLayer> = HashMap::new();
    let mut block_headers: Vec<BlockHeaderInfo> = Vec::new();
    let mut group_records: Vec<GroupRecord> = Vec::new();
    let mut dict_names: HashMap<u64, String> = HashMap::new();
    let mut pending_entities: Vec<PendingEntity> = Vec::new();
    let mut source_curves = HashMap::<u64, super::DwgSourceCurve>::new();
    let mut evidence = super::evidence::SourceGraph::default();
    if collect_source_curves {
        evidence.indexed_object_records = handle_rows.len();
        evidence.decoded_class_table_entries = classes.len();
    }
    let mut pending_polylines: HashMap<u64, (bool, [f64; 3], u64, Option<i32>, u8, Option<u64>)> =
        HashMap::new();
    let mut pending_vertices: HashMap<u64, Vec<([f64; 3], f64)>> = HashMap::new();
    let mut skipped_unknown = 0usize;
    let mut skipped_classes: HashMap<String, usize> = HashMap::new();
    let mut skipped_errors = 0usize;

    for &(map_handle, offset) in handle_rows {
        let Some(mut streams) = split_object_record(release, objects, offset) else {
            if collect_source_curves { evidence.unreadable_object_headers += 1; }
            continue;
        };
        streams.data.codepage = codepage;
        let mapped_kind = resolve_entity_kind(streams.object_type, classes);
        if collect_source_curves {
            evidence.object_types.insert(map_handle, streams.object_type);
            if streams.object_type >= 500 {
                let info = classes.get(&streams.object_type);
                let stats = evidence.dynamic_classes.entry(streams.object_type).or_insert_with(|| {
                    super::evidence::DynamicClassEvidence {
                        object_type_code: streams.object_type,
                        dxf_class_name: info.map(|i| i.dxf_name.clone()),
                        is_graphical_entity: info.map(|i| i.is_entity),
                        decoder_dispatch_available: mapped_kind.is_some(),
                        indexed_source_records: 0,
                        decoded_graphical_source_handles: 0,
                    }
                });
                stats.indexed_source_records += 1;
            }
        }
        let Some(kind) = mapped_kind else {
            if streams.object_type >= 500 {
                match classes.get(&streams.object_type) {
                    Some(info) if info.is_entity => {
                        skipped_unknown += 1;
                        *skipped_classes.entry(info.dxf_name.clone()).or_insert(0) += 1;
                    }
                    Some(_) => {
                        // Dynamic non-graphical object (SCALE, VISUALSTYLE, MATERIAL, etc.).
                    }
                    None => {
                        skipped_unknown += 1;
                    }
                }
            } else if is_graphical_builtin(streams.object_type) {
                skipped_unknown += 1;
            }
            continue;
        };

        match kind {
            OT_LAYER => {
                if let Ok((h, layer)) =
                    decode_layer(release, &mut streams.data, streams.strings.as_mut())
                {
                    layer_map.insert(h, layer);
                } else {
                    skipped_errors += 1;
                }
            }
            OT_BLOCK_HEADER => {
                if let Ok(bh) = decode_block_header(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    block_headers.push(bh);
                } else {
                    skipped_errors += 1;
                }
            }
            OT_GROUP => {
                if let Ok(grp) = decode_group(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    group_records.push(grp);
                } else {
                    skipped_errors += 1;
                }
            }
            OT_DICTIONARY => {
                let names = decode_dictionary_names(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                );
                for (k, v) in names {
                    dict_names.entry(k).or_insert(v);
                }
            }
            OT_LINE => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    let res = (|| -> Result<[[f64; 3]; 2], &'static str> {
                        if matches!(release, DwgRelease::R2000 | DwgRelease::R2004 | DwgRelease::R2007 | DwgRelease::R2010 | DwgRelease::R2013 | DwgRelease::R2018) {
                            let z_zero = r.b()?;
                            let sx = r.rd()?;
                            let ex = r.dd(sx)?;
                            let sy = r.rd()?;
                            let ey = r.dd(sy)?;
                            let (sz, ez) = if z_zero {
                                (0.0, 0.0)
                            } else {
                                let z0 = r.rd()?;
                                (z0, r.dd(z0)?)
                            };
                            Ok([[sx, sy, sz], [ex, ey, ez]])
                        } else {
                            Ok([r.rd3()?, r.rd3()?])
                        }
                    })();
                    if let Ok([start, end]) = res {
                        if collect_source_curves {
                            source_curves.insert(
                                common.self_handle,
                                super::DwgSourceCurve::Line { start, end },
                            );
                        }
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Line {
                                layer: String::new(),
                                aci: common.aci,
                                start,
                                end,
                            },
                            block_header_handle: None,
                        });
                    } else {
                        skipped_errors += 1;
                    }
                }
            }
            OT_CIRCLE => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    if let (Ok(center), Ok(radius)) = (r.bd3(), r.bd()) {
                        let thickness = r.bt(release);
                        let extrusion = r.be();
                        if collect_source_curves
                            && thickness == Ok(0.0)
                            && extrusion == Ok([0.0, 0.0, 1.0])
                            && radius > 0.0
                        {
                            source_curves.insert(
                                common.self_handle,
                                super::DwgSourceCurve::Circle { center, radius },
                            );
                        }
                        let ext = extrusion.unwrap_or([0.0, 0.0, 1.0]);
                        let center = ocs_to_wcs(center, ext);
                        if radius > 0.0 {
                            pending_entities.push(PendingEntity {
                                handle: common.self_handle,
                                entmode: common.entmode,
                                owner_handle: common.owner_handle,
                                layer_handle: common.layer_handle,
                                entity: CadEntity::Circle {
                                    layer: String::new(),
                                    aci: common.aci,
                                    center,
                                    radius,
                                },
                                block_header_handle: None,
                            });
                        }
                    }
                }
            }
            OT_ARC => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    if let (Ok(center), Ok(radius)) = (r.bd3(), r.bd()) {
                        let thickness = r.bt(release);
                        let extrusion = r.be();
                        let ext = extrusion.unwrap_or([0.0, 0.0, 1.0]);
                        let a0_raw = r.bd();
                        let a0 = a0_raw.unwrap_or(0.0).to_degrees();
                        let a1_raw = r.bd();
                        let a1 = a1_raw.unwrap_or(std::f64::consts::TAU).to_degrees();
                        if collect_source_curves
                            && thickness == Ok(0.0)
                            && extrusion == Ok([0.0, 0.0, 1.0])
                            && radius > 0.0
                        {
                            if let (Ok(start_rad), Ok(end_rad)) = (a0_raw, a1_raw) {
                                source_curves.insert(
                                    common.self_handle,
                                    super::DwgSourceCurve::Arc {
                                        center,
                                        radius,
                                        start_rad,
                                        end_rad,
                                    },
                                );
                            }
                        }
                        let center = ocs_to_wcs(center, ext);
                        if radius > 0.0 {
                            pending_entities.push(PendingEntity {
                                handle: common.self_handle,
                                entmode: common.entmode,
                                owner_handle: common.owner_handle,
                                layer_handle: common.layer_handle,
                                entity: CadEntity::Arc {
                                    layer: String::new(),
                                    aci: common.aci,
                                    center,
                                    radius,
                                    start_deg: a0,
                                    end_deg: a1,
                                },
                                block_header_handle: None,
                            });
                        }
                    }
                }
            }
            OT_ELLIPSE => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    if let (Ok(center), Ok(major_axis), Ok(_ext), Ok(minor_ratio), Ok(s), Ok(e)) = (
                        r.bd3(),
                        r.bd3(),
                        r.bd3(),
                        r.bd(),
                        r.bd(),
                        r.bd(),
                    ) {
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Ellipse {
                                layer: String::new(),
                                aci: common.aci,
                                center,
                                major_axis,
                                minor_ratio: minor_ratio.clamp(1e-6, 1.0),
                                start_param: s,
                                end_param: e,
                            },
                            block_header_handle: None,
                        });
                    }
                }
            }
            OT_SPLINE => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    let scenario = r.bl().unwrap_or(1);
                    if release.is_r2013_plus() {
                        let _spline_flags = r.bl();
                        let _knot_param = r.bl();
                    }
                    let degree = r.bl().unwrap_or(3).max(1);
                    let mut control_points = Vec::new();
                    let mut fit_points = Vec::new();
                    let mut closed = false;
                    if scenario == 2 {
                        let _fit_tol = r.bd();
                        let _beg_tan = r.bd3();
                        let _end_tan = r.bd3();
                        let nfit = r.bl().unwrap_or(0) as usize;
                        for _ in 0..nfit.min(16_384) {
                            if let Ok(p) = r.bd3() {
                                fit_points.push(p);
                            } else {
                                break;
                            }
                        }
                    } else {
                        let rational = r.b().unwrap_or(false);
                        closed = r.b().unwrap_or(false);
                        let _periodic = r.b().unwrap_or(false);
                        let _ktol = r.bd();
                        let _ctol = r.bd();
                        let nknots = r.bl().unwrap_or(0) as usize;
                        let nctrl = r.bl().unwrap_or(0) as usize;
                        let weighted = r.b().unwrap_or(rational);
                        for _ in 0..nknots.min(16_384) {
                            let _ = r.bd();
                        }
                        for _ in 0..nctrl.min(16_384) {
                            if let Ok(p) = r.bd3() {
                                if weighted {
                                    let _ = r.bd();
                                }
                                control_points.push(p);
                            } else {
                                break;
                            }
                        }
                    }
                    if control_points.len() >= 2 || fit_points.len() >= 2 {
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Spline {
                                layer: String::new(),
                                aci: common.aci,
                                control_points,
                                fit_points,
                                closed,
                                degree,
                            },
                            block_header_handle: None,
                        });
                    }
                }
            }
            OT_LWPOLYLINE => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    let res = (|| -> Result<(Vec<[f64; 3]>, bool), &'static str> {
                        let flags = r.bs()?;
                        if flags & 4 != 0 {
                            let _const_w = r.bd()?;
                        }
                        let elevation = if flags & 8 != 0 { r.bd()? } else { 0.0 };
                        if flags & 2 != 0 {
                            let _thick = r.bd()?;
                        }
                        let ext = if flags & 1 != 0 {
                            r.bd3()?
                        } else {
                            [0.0, 0.0, 1.0]
                        };
                        let count = r.bl()? as usize;
                        if count == 0 || count > 200_000 {
                            return Err("invalid lwpolyline vertex count");
                        }
                        let num_bulges = if flags & 16 != 0 { r.bl()? as usize } else { 0 };
                        let num_ids = if release.is_r2010_plus() && flags & 1024 != 0 {
                            r.bl()? as usize
                        } else {
                            0
                        };
                        let num_widths = if flags & 32 != 0 { r.bl()? as usize } else { 0 };
                        let mut verts = Vec::with_capacity(count);
                        let mut cur = r.rd2()?;
                        verts.push(cur);
                        for _ in 1..count {
                            cur = [r.dd(cur[0])?, r.dd(cur[1])?];
                            verts.push(cur);
                        }
                        let mut bulges = Vec::with_capacity(num_bulges.min(count));
                        for _ in 0..num_bulges.min(count) {
                            bulges.push(r.bd().unwrap_or(0.0));
                        }
                        for _ in 0..num_ids.min(count) {
                            let _ = r.bl();
                        }
                        for _ in 0..num_widths.min(count) {
                            let _ = r.bd();
                            let _ = r.bd();
                        }
                        let closed = (flags & 512) != 0;
                        if collect_source_curves
                            && flags & (2 | 4 | 16 | 32) == 0
                            && ext == [0.0, 0.0, 1.0]
                            && count >= 2
                        {
                            source_curves.insert(
                                common.self_handle,
                                super::DwgSourceCurve::Polyline {
                                    points: verts.iter().map(|p| [p[0], p[1], elevation]).collect(),
                                    closed,
                                },
                            );
                        }
                        let pts = tessellate_2d_bulges(&verts, &bulges, elevation, closed)
                            .into_iter()
                            .map(|p| ocs_to_wcs(p, ext))
                            .collect();
                        Ok((pts, closed))
                    })();
                    if let Ok((points, closed)) = res {
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Polyline {
                                layer: String::new(),
                                aci: common.aci,
                                points,
                                closed,
                            },
                            block_header_handle: None,
                        });
                    } else {
                        skipped_errors += 1;
                    }
                }
            }
            OT_POLYLINE_2D | OT_POLYLINE_3D => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    let (closed, ext) = if kind == OT_POLYLINE_2D {
                        let flags = r.bs().unwrap_or(0);
                        let _curve_type = r.bs();
                        let _sw = r.bd();
                        let _ew = r.bd();
                        let _t = r.bt(release);
                        let _elev = r.bd();
                        let ext = r.be().unwrap_or([0.0, 0.0, 1.0]);
                        ((flags & 1) != 0, ext)
                    } else {
                        let _spline = r.rc();
                        let flags = r.rc().unwrap_or(0);
                        ((flags & 1) != 0, [0.0, 0.0, 1.0])
                    };
                    pending_polylines.insert(
                        common.self_handle,
                        (closed, ext, common.layer_handle, common.aci, common.entmode, common.owner_handle),
                    );
                }
            }
            OT_VERTEX_2D | OT_VERTEX_3D => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    let _flags = r.rc().unwrap_or(0);
                    if let Ok(pt) = r.bd3() {
                        let bulge = if kind == OT_VERTEX_2D {
                            let _sw = r.bd().unwrap_or(0.0);
                            let _ew = r.bd().unwrap_or(0.0);
                            let _tan = r.bd().unwrap_or(0.0);
                            r.bd().unwrap_or(0.0)
                        } else {
                            0.0
                        };
                        if let Some(owner) = common.owner_handle {
                            pending_vertices.entry(owner).or_default().push((pt, bulge));
                        }
                    }
                }
            }
            OT_POINT => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    if let Ok(position) = streams.data.bd3() {
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Point {
                                layer: String::new(),
                                aci: common.aci,
                                position,
                            },
                            block_header_handle: None,
                        });
                    }
                }
            }
            OT_3DFACE => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    let has_no_flags = r.b().unwrap_or(false);
                    let z_is_zero = r.b().unwrap_or(false);
                    if let (Ok(x0), Ok(y0)) = (r.rd(), r.rd()) {
                        let z0 = if z_is_zero { 0.0 } else { r.rd().unwrap_or(0.0) };
                        let p0 = [x0, y0, z0];
                        let p1 = [
                            r.dd(x0).unwrap_or(x0),
                            r.dd(y0).unwrap_or(y0),
                            r.dd(z0).unwrap_or(z0),
                        ];
                        let p2 = [
                            r.dd(p1[0]).unwrap_or(p1[0]),
                            r.dd(p1[1]).unwrap_or(p1[1]),
                            r.dd(p1[2]).unwrap_or(p1[2]),
                        ];
                        let p3 = [
                            r.dd(p2[0]).unwrap_or(p2[0]),
                            r.dd(p2[1]).unwrap_or(p2[1]),
                            r.dd(p2[2]).unwrap_or(p2[2]),
                        ];
                        let _ = has_no_flags;
                        let is_triangle = p2 == p3;
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Face3D {
                                layer: String::new(),
                                aci: common.aci,
                                vertices: [p0, p1, p2, p3],
                                is_triangle,
                            },
                            block_header_handle: None,
                        });
                    }
                }
            }
            OT_SOLID | OT_TRACE => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    let _t = r.bt(release);
                    let z = r.bd().unwrap_or(0.0);
                    if let (Ok(a), Ok(b), Ok(c), Ok(d)) = (r.rd2(), r.rd2(), r.rd2(), r.rd2()) {
                        let ext = r.be().unwrap_or([0.0, 0.0, 1.0]);
                        let v0 = ocs_to_wcs([a[0], a[1], z], ext);
                        let v1 = ocs_to_wcs([b[0], b[1], z], ext);
                        let v2 = ocs_to_wcs([d[0], d[1], z], ext);
                        let v3 = ocs_to_wcs([c[0], c[1], z], ext);
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Face3D {
                                layer: String::new(),
                                aci: common.aci,
                                vertices: [v0, v1, v2, v3],
                                is_triangle: c == d,
                            },
                            block_header_handle: None,
                        });
                    }
                }
            }
            OT_TEXT | OT_ATTRIB => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    let dataflags = r.rc().unwrap_or(0);
                    let elevation = if dataflags & 1 == 0 {
                        r.rd().unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    let ip = r.rd2().unwrap_or([0.0, 0.0]);
                    let _ap = if dataflags & 2 == 0 {
                        [r.dd(ip[0]).unwrap_or(ip[0]), r.dd(ip[1]).unwrap_or(ip[1])]
                    } else {
                        ip
                    };
                    let ext = r.be().unwrap_or([0.0, 0.0, 1.0]);
                    let _thick = r.bt(release);
                    let _oblique = if dataflags & 4 == 0 {
                        r.rd().unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    let rot_rad = if dataflags & 8 == 0 {
                        r.rd().unwrap_or(0.0)
                    } else {
                        0.0
                    };
                    let height = r.rd().unwrap_or(2.5).abs();
                    let _width = if dataflags & 16 == 0 {
                        r.rd().unwrap_or(1.0)
                    } else {
                        1.0
                    };
                    let text = r
                        .read_text(release, streams.strings.as_mut())
                        .unwrap_or_default();
                    let _gen = if dataflags & 32 == 0 {
                        r.bs().unwrap_or(0)
                    } else {
                        0
                    };
                    let _halign = if dataflags & 64 == 0 {
                        r.bs().unwrap_or(0)
                    } else {
                        0
                    };
                    let _valign = if dataflags & 128 == 0 {
                        r.bs().unwrap_or(0)
                    } else {
                        0
                    };
                    let position = ocs_to_wcs([ip[0], ip[1], elevation], ext);
                    if !text.is_empty() {
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Text {
                                layer: String::new(),
                                aci: common.aci,
                                position,
                                text: dwg_display_text(&text),
                                height: if height > 0.0 { height } else { 2.5 },
                                rotation_deg: rot_rad.to_degrees(),
                            },
                            block_header_handle: None,
                        });
                    }
                }
            }
            OT_MTEXT => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    let position = r.bd3().unwrap_or([0.0, 0.0, 0.0]);
                    let _ext = r.bd3().unwrap_or([0.0, 0.0, 1.0]);
                    let xdir = r.bd3().unwrap_or([1.0, 0.0, 0.0]);
                    let _rect_w = r.bd();
                    if release.is_r2007_or_later() {
                        let _rect_h = r.bd();
                    }
                    let height = r.bd().unwrap_or(2.5).abs();
                    let _attach = r.bs();
                    let _flow = r.bs();
                    let _ext_h = r.bd();
                    let _ext_w = r.bd();
                    let text = r
                        .read_text(release, streams.strings.as_mut())
                        .unwrap_or_default();
                    let rot_deg = xdir[1].atan2(xdir[0]).to_degrees();
                    if !text.is_empty() {
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Text {
                                layer: String::new(),
                                aci: common.aci,
                                position,
                                text: dwg_display_text(&text),
                                height: if height > 0.0 { height } else { 2.5 },
                                rotation_deg: rot_deg,
                            },
                            block_header_handle: None,
                        });
                    }
                }
            }
            OT_INSERT | OT_MINSERT => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    let r = &mut streams.data;
                    let insertion = r.bd3().unwrap_or([0.0, 0.0, 0.0]);
                    let scale = match r.bb().unwrap_or(3) {
                        3 => [1.0, 1.0, 1.0],
                        1 => [
                            1.0,
                            r.dd(1.0).unwrap_or(1.0),
                            r.dd(1.0).unwrap_or(1.0),
                        ],
                        2 => {
                            // Per ODA §20.4.9: scale_flag==2 stores one uniform RD.
                            let s = r.rd().unwrap_or(1.0);
                            [s, s, s]
                        }
                        _ => {
                            let sx = r.rd().unwrap_or(1.0);
                            [sx, r.dd(sx).unwrap_or(sx), r.dd(sx).unwrap_or(sx)]
                        }
                    };
                    let rot_rad = r.bd().unwrap_or(0.0);
                    let _ext = r.bd3().unwrap_or([0.0, 0.0, 1.0]);
                    let has_attribs = r.b().unwrap_or(false);
                    if has_attribs && release.is_r2004_plus() {
                        let _owned_obj_count = r.bl().unwrap_or(0);
                    }
                    let insert_array = if kind == OT_MINSERT {
                        let cols = u32::from(r.bs().unwrap_or(1)).max(1);
                        let rows = u32::from(r.bs().unwrap_or(1)).max(1);
                        let col_sp = r.bd().unwrap_or(0.0);
                        let row_sp = r.bd().unwrap_or(0.0);
                        if cols > 1 || rows > 1 {
                            Some(CadInsertArray {
                                columns: cols,
                                rows,
                                column_spacing: col_sp,
                                row_spacing: row_sp,
                            })
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let bh_handle = streams
                        .handles
                        .resolve_handle(common.self_handle)
                        .ok()
                        .map(|(_, v)| v);
                    pending_entities.push(PendingEntity {
                        handle: common.self_handle,
                        entmode: common.entmode,
                        owner_handle: common.owner_handle,
                        layer_handle: common.layer_handle,
                        entity: CadEntity::Insert {
                            layer: String::new(),
                            aci: common.aci,
                            block_name: String::new(),
                            insertion,
                            scale,
                            rotation_deg: rot_rad.to_degrees(),
                            insert_array,
                        },
                        block_header_handle: bh_handle,
                    });
                }
            }
            OT_HATCH => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    if let Ok((pattern_name, solid, loops)) =
                        decode_hatch(release, &mut streams.data, streams.strings.as_mut())
                    {
                        if !loops.is_empty() {
                            pending_entities.push(PendingEntity {
                                handle: common.self_handle,
                                entmode: common.entmode,
                                owner_handle: common.owner_handle,
                                layer_handle: common.layer_handle,
                                entity: CadEntity::Hatch {
                                    layer: String::new(),
                                    aci: common.aci,
                                    pattern_name,
                                    solid,
                                    loops,
                                },
                                block_header_handle: None,
                            });
                        }
                    } else {
                        skipped_errors += 1;
                    }
                }
            }
            OT_DIM_ORDINATE
            | OT_DIM_LINEAR
            | OT_DIM_ALIGNED
            | OT_DIM_ANG3PT
            | OT_DIM_ANG2LN
            | OT_DIM_RADIUS
            | OT_DIM_DIAMETER => {
                if let Ok(common) = read_common_entity(
                    release,
                    &mut streams.data,
                    &mut streams.handles,
                    streams.strings.as_mut(),
                ) {
                    // Dimension entities store handle 0 = dimstyle, handle 1 = anonymous *D block header.
                    if let Ok((_, dimstyle)) = streams.handles.resolve_handle(common.self_handle) {
                        if let Ok((_, anon_bh)) =
                            streams.handles.resolve_handle(common.self_handle)
                        {
                            if anon_bh != 0 {
                                if collect_source_curves {
                                    evidence.dimensions.insert(
                                        common.self_handle,
                                        super::evidence::DimensionLink {
                                            kind,
                                            dimstyle,
                                            anonymous_block: anon_bh,
                                        },
                                    );
                                }
                                pending_entities.push(PendingEntity {
                                    handle: common.self_handle,
                                    entmode: common.entmode,
                                    owner_handle: common.owner_handle,
                                    layer_handle: common.layer_handle,
                                    entity: CadEntity::Insert {
                                        layer: String::new(),
                                        aci: common.aci,
                                        block_name: String::new(),
                                        insertion: [0.0, 0.0, 0.0],
                                        scale: [1.0, 1.0, 1.0],
                                        rotation_deg: 0.0,
                                        insert_array: None,
                                    },
                                    block_header_handle: Some(anon_bh),
                                });
                            }
                        }
                    }
                }
            }
            OT_TCH_TEXT => {
                let decoded = (|| -> Result<(EntityCommon, [f64; 3], String, f64, f64), &'static str> {
                    let common = read_common_entity(
                        release,
                        &mut streams.data,
                        &mut streams.handles,
                        streams.strings.as_mut(),
                    )?;
                    let base = read_tdb_base(release, &mut streams.data, streams.strings.as_mut())?;
                    let pos = streams.data.bd3()?;
                    let paper_h = streams.data.bd()?;
                    let rot_rad = streams.data.bd()?;
                    let raw_text = streams.data.read_text(release, streams.strings.as_mut())?;
                    if !valid_tch_coord3(pos) || !valid_tch_height(paper_h) || !rot_rad.is_finite() {
                        return Err("invalid TCH_TEXT payload");
                    }
                    let text = dwg_display_text(&raw_text);
                    if text.trim().is_empty() {
                        return Err("empty TCH_TEXT");
                    }
                    Ok((common, pos, text, paper_h * base.scale, rot_rad.to_degrees()))
                })();
                match decoded {
                    Ok((common, position, text, height, rotation_deg)) => {
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Text {
                                layer: String::new(),
                                aci: common.aci,
                                position,
                                text,
                                height,
                                rotation_deg,
                            },
                            block_header_handle: None,
                        });
                    }
                    Err(_) => {
                        skipped_unknown += 1;
                        *skipped_classes.entry("TCH_TEXT".to_string()).or_insert(0) += 1;
                    }
                }
            }
            OT_TCH_MTEXT => {
                let decoded = (|| -> Result<(EntityCommon, [f64; 3], String, f64, f64), &'static str> {
                    let common = read_common_entity(
                        release,
                        &mut streams.data,
                        &mut streams.handles,
                        streams.strings.as_mut(),
                    )?;
                    let base = read_tdb_base(release, &mut streams.data, streams.strings.as_mut())?;
                    let pos = streams.data.bd3()?;
                    let paper_h = streams.data.bd()?;
                    let raw_text = streams.data.read_text(release, streams.strings.as_mut())?;
                    if !valid_tch_coord3(pos) || !valid_tch_height(paper_h) {
                        return Err("invalid TCH_MTEXT payload");
                    }
                    let text = dwg_display_text(&raw_text);
                    if text.trim().is_empty() {
                        return Err("empty TCH_MTEXT");
                    }
                    Ok((common, pos, text, paper_h * base.scale, base.angle_rad.to_degrees()))
                })();
                match decoded {
                    Ok((common, position, text, height, rotation_deg)) => {
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Text {
                                layer: String::new(),
                                aci: common.aci,
                                position,
                                text,
                                height,
                                rotation_deg,
                            },
                            block_header_handle: None,
                        });
                    }
                    Err(_) => {
                        skipped_unknown += 1;
                        *skipped_classes.entry("TCH_MTEXT".to_string()).or_insert(0) += 1;
                    }
                }
            }
            OT_TCH_ELEVATION => {
                let decoded = (|| -> Result<(EntityCommon, [f64; 3], String, f64, f64, String, Option<String>), &'static str> {
                    let common = read_common_entity(
                        release,
                        &mut streams.data,
                        &mut streams.handles,
                        streams.strings.as_mut(),
                    )?;
                    let base = read_tdb_base(release, &mut streams.data, streams.strings.as_mut())?;
                    let r = &mut streams.data;
                    let paper_h = r.bd()?;
                    // TCH_ELEVATION style flags: bs, bs, rc, bs, 6x bool.
                    let _ = r.bs()?;
                    let _ = r.bs()?;
                    let _ = r.rc()?;
                    let _ = r.bs()?;
                    for _ in 0..6 {
                        let _ = r.b()?;
                    }
                    let xy = r.rd2()?;
                    let elev_text = r.read_text(release, streams.strings.as_mut())?;
                    let suffix = r.read_text(release, streams.strings.as_mut()).ok();
                    if !valid_tch_coord(xy) || !valid_tch_height(paper_h) {
                        // The separately decoded text stream may still contain a
                        // genuine label. Do not publish a guessed geometric anchor.
                        if collect_source_curves
                            && !valid_tch_coord(xy)
                            && valid_tch_height(paper_h)
                            && !dwg_display_text(&elev_text).trim().is_empty()
                        {
                            evidence.unlocated_elevations.insert(
                                common.self_handle,
                                super::evidence::UnlocatedElevation {
                                    source_handle_hex: format!("{:x}", common.self_handle),
                                    source_entity_type_code: streams.object_type,
                                    source_dxf_class_name: "TCH_ELEVATION",
                                    source_layer_handle_hex: format!("{:x}", common.layer_handle),
                                    source_layer: None,
                                    source_owner_handle_hex: common.owner_handle.map(|h| format!("{h:x}")),
                                    source_entity_mode_code: common.entmode,
                                    elevation_source: super::evidence::ElevationSource { label: elev_text, suffix },
                                    source_world_anchor: None,
                                    anchor_status: "unavailable_invalid_coordinate",
                                },
                            );
                        }
                        return Err("invalid TCH_ELEVATION payload");
                    }
                    let text = dwg_display_text(&elev_text);
                    if text.trim().is_empty() {
                        return Err("empty TCH_ELEVATION");
                    }
                    Ok((
                        common,
                        [xy[0], xy[1], 0.0],
                        text,
                        paper_h * base.scale,
                        base.angle_rad.to_degrees(),
                        elev_text,
                        suffix,
                    ))
                })();
                match decoded {
                    Ok((common, position, text, height, rotation_deg, label, suffix)) => {
                        if collect_source_curves {
                            evidence.elevations.insert(
                                common.self_handle,
                                super::evidence::ElevationSource { label, suffix },
                            );
                        }
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Text {
                                layer: String::new(),
                                aci: common.aci,
                                position,
                                text,
                                height,
                                rotation_deg,
                            },
                            block_header_handle: None,
                        });
                    }
                    Err(_) => {
                        skipped_unknown += 1;
                        *skipped_classes
                            .entry("TCH_ELEVATION".to_string())
                            .or_insert(0) += 1;
                    }
                }
            }
            OT_TCH_COORD => {
                let decoded = (|| -> Result<(EntityCommon, [f64; 2], [f64; 2], [f64; 2], f64, f64), &'static str> {
                    let common = read_common_entity(
                        release,
                        &mut streams.data,
                        &mut streams.handles,
                        streams.strings.as_mut(),
                    )?;
                    let base = read_tdb_base(release, &mut streams.data, streams.strings.as_mut())?;
                    let r = &mut streams.data;
                    let paper_h = r.bd()?;
                    // TCH_COORD style flags: bs, bs, rc, 16-bit flag word.
                    let _ = r.bs()?;
                    let _ = r.bs()?;
                    let _ = r.rc()?;
                    let _ = r.bits(16)?;
                    let p0 = r.rd2()?;
                    let disp = r.rd2()?;
                    let p1 = r.rd2()?;
                    if !valid_tch_coord(p0)
                        || !valid_tch_coord(disp)
                        || !valid_tch_coord(p1)
                        || !valid_tch_height(paper_h)
                    {
                        return Err("invalid TCH_COORD payload");
                    }
                    Ok((common, p0, disp, p1, paper_h * base.scale, base.angle_rad.to_degrees()))
                })();
                match decoded {
                    Ok((common, p0, disp, p1, height, rotation_deg)) => {
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Line {
                                layer: String::new(),
                                aci: common.aci,
                                start: [p0[0], p0[1], 0.0],
                                end: [p1[0], p1[1], 0.0],
                            },
                            block_header_handle: None,
                        });
                        pending_entities.push(PendingEntity {
                            handle: common.self_handle,
                            entmode: common.entmode,
                            owner_handle: common.owner_handle,
                            layer_handle: common.layer_handle,
                            entity: CadEntity::Text {
                                layer: String::new(),
                                aci: common.aci,
                                position: [p1[0], p1[1], 0.0],
                                text: format!("X={:.2} Y={:.2}", disp[0], disp[1]),
                                height,
                                rotation_deg,
                            },
                            block_header_handle: None,
                        });
                    }
                    Err(_) => {
                        skipped_unknown += 1;
                        *skipped_classes.entry("TCH_COORD".to_string()).or_insert(0) += 1;
                    }
                }
            }
            OT_BLOCK => {
                let _ = map_handle;
            }
            _ => {
                if is_graphical_builtin(streams.object_type) {
                    skipped_unknown += 1;
                }
            }
        }
    }

    // Materialize assembled POLYLINE_2D / POLYLINE_3D entities.
    for (poly_h, (closed, ext, layer_h, aci, entmode, owner_h)) in pending_polylines {
        if let Some(verts) = pending_vertices.remove(&poly_h) {
            if verts.len() >= 2 {
                let pts2: Vec<[f64; 2]> = verts.iter().map(|(p, _)| [p[0], p[1]]).collect();
                let bulges: Vec<f64> = verts.iter().map(|(_, b)| *b).collect();
                let z0 = verts[0].0[2];
                let pts = tessellate_2d_bulges(&pts2, &bulges, z0, closed)
                    .into_iter()
                    .enumerate()
                    .map(|(idx, p)| {
                        let z = if idx < verts.len() && bulges.iter().all(|b| b.abs() < 1e-9) {
                            verts[idx].0[2]
                        } else {
                            p[2]
                        };
                        ocs_to_wcs([p[0], p[1], z], ext)
                    })
                    .collect();
                pending_entities.push(PendingEntity {
                    handle: poly_h,
                    entmode,
                    owner_handle: owner_h,
                    layer_handle: layer_h,
                    entity: CadEntity::Polyline {
                        layer: String::new(),
                        aci,
                        points: pts,
                        closed,
                    },
                    block_header_handle: None,
                });
            }
        }
    }

    // Build block header lookups, disambiguate duplicate names (e.g. multiple `*D` blocks),
    // and build reverse owner map.
    let mut bh_by_handle: HashMap<u64, &BlockHeaderInfo> = HashMap::new();
    let mut bh_handle_to_name: HashMap<u64, String> = HashMap::new();
    let mut used_block_names: HashMap<String, usize> = HashMap::new();
    let mut owned_to_bh: HashMap<u64, u64> = HashMap::new();
    for bh in &block_headers {
        bh_by_handle.insert(bh.handle, bh);
        let upper = bh.name.to_ascii_uppercase();
        let unique_name = if bh.name.is_empty()
            || upper == "*MODEL_SPACE"
            || upper.starts_with("*PAPER_SPACE")
        {
            bh.name.clone()
        } else {
            let entry = used_block_names.entry(upper).or_insert(0);
            let out = if *entry == 0 {
                bh.name.clone()
            } else {
                format!("{}#{:x}", bh.name, bh.handle)
            };
            *entry += 1;
            out
        };
        bh_handle_to_name.insert(bh.handle, unique_name);
        for &eh in &bh.owned_handles {
            owned_to_bh.insert(eh, bh.handle);
        }
    }

    for row in evidence.unlocated_elevations.values_mut() {
        row.source_layer = u64::from_str_radix(&row.source_layer_handle_hex, 16)
            .ok()
            .and_then(|h| layer_map.get(&h))
            .map(|l| l.name.clone());
    }
    let mut layers: Vec<CadLayer> = layer_map.values().cloned().collect();
    if !layers.iter().any(|l| l.name == "0") {
        let rgb = aci_to_rgb(7);
        layers.insert(
            0,
            CadLayer {
                name: "0".to_string(),
                aci_color: 7,
                rgb,
                color_hex: "#E6EAF0".to_string(),
                visible: true,
                frozen: false,
                locked: false,
                linetype: "CONTINUOUS".to_string(),
                entity_count: 0,
            },
        );
    }

    let mut raw_top_entities: Vec<(u64, CadEntity)> = Vec::new();
    let mut block_entities: HashMap<u64, Vec<CadEntity>> = HashMap::new();
    let mut entity_owner_map: HashMap<u64, u64> = HashMap::new();
    for pe in &pending_entities {
        if let Some(owner) = pe.owner_handle {
            entity_owner_map.insert(pe.handle, owner);
        }
    }

    for mut pe in pending_entities {
        // Resolve layer name.
        let layer_name = layer_map
            .get(&pe.layer_handle)
            .map(|l| l.name.clone())
            .unwrap_or_else(|| "0".to_string());
        set_entity_layer(&mut pe.entity, layer_name);

        // Resolve INSERT block name using disambiguated handle->name map.
        if let CadEntity::Insert { block_name, .. } = &mut pe.entity {
            if let Some(bh_h) = pe.block_header_handle {
                if let Some(uname) = bh_handle_to_name.get(&bh_h) {
                    *block_name = uname.clone();
                }
            }
        }

        // Determine owning block (model space vs paper space vs user block),
        // walking up parent entity owners (e.g. ATTRIB -> INSERT -> BLOCK_HEADER).
        let mut owner_bh_handle = None;
        let mut cur = pe
            .owner_handle
            .or_else(|| owned_to_bh.get(&pe.handle).copied());
        for _ in 0..8 {
            let Some(h) = cur else { break };
            if bh_by_handle.contains_key(&h) {
                owner_bh_handle = Some(h);
                break;
            }
            let next = owned_to_bh
                .get(&h)
                .copied()
                .or_else(|| entity_owner_map.get(&h).copied());
            if next == Some(h) {
                break;
            }
            cur = next;
        }
        if let Some(bh_h) = owner_bh_handle {
            if let Some(bh) = bh_by_handle.get(&bh_h) {
                let upper = bh.name.to_ascii_uppercase();
                if upper == "*MODEL_SPACE" {
                    raw_top_entities.push((pe.handle, pe.entity));
                } else if upper.starts_with("*PAPER_SPACE") {
                    continue;
                } else {
                    if collect_source_curves {
                        evidence.members.entry(bh.handle).or_default().push(pe.handle);
                    }
                    block_entities.entry(bh.handle).or_default().push(pe.entity);
                }
                continue;
            }
        }

        if pe.entmode == 1 {
            continue; // paper space
        }
        raw_top_entities.push((pe.handle, pe.entity));
    }

    // Materialize non-empty CadBlocks.
    let mut blocks = HashMap::new();
    for bh in &block_headers {
        let upper = bh.name.to_ascii_uppercase();
        if bh.name.is_empty() || upper == "*MODEL_SPACE" || upper.starts_with("*PAPER_SPACE") {
            continue;
        }
        let ents = block_entities.remove(&bh.handle).unwrap_or_default();
        if !ents.is_empty() {
            let uname = bh_handle_to_name
                .get(&bh.handle)
                .cloned()
                .unwrap_or_else(|| bh.name.clone());
            if collect_source_curves {
                evidence.block_handles.insert(uname.clone(), bh.handle);
            }
            blocks.insert(
                uname.clone(),
                CadBlock {
                    name: uname,
                    flags: bh.flags,
                    xref_path: None,
                    base_point: bh.base_point,
                    entities: ents,
                },
            );
        }
    }

    // Drop top-level INSERTs referencing missing/empty metadata blocks (e.g. AVE_RENDER / AR3_INFO)
    // so nominal [0,0,0] anchors do not pollute drawing bounds or shift origin centering.
    let mut top_entities: Vec<CadEntity> = Vec::with_capacity(raw_top_entities.len());
    let mut source_rows = Vec::with_capacity(if collect_source_curves {
        raw_top_entities.len()
    } else {
        0
    });
    let mut handle_to_top_index: HashMap<u64, usize> = HashMap::new();
    for (handle, entity) in raw_top_entities {
        if let CadEntity::Insert { block_name, .. } = &entity {
            if !blocks.contains_key(block_name) {
                continue;
            }
        }
        let idx = top_entities.len();
        handle_to_top_index.insert(handle, idx);
        if collect_source_curves {
            source_rows.push(super::DwgSourceCurveRow {
                source_ordinal: idx,
                source_handle: handle,
                source_handle_hex: format!("{handle:x}"),
                source_layer: entity.layer().to_string(),
                kind: super::reference::dwg_kind(&entity).to_string(),
                curve: source_curves.remove(&handle),
            });
        }
        top_entities.push(entity);
    }

    if collect_source_curves {
        let retained: std::collections::BTreeSet<_> = source_rows
            .iter()
            .map(|r| r.source_handle)
            .chain(evidence.members.values().flatten().copied())
            .collect();
        for handle in retained {
            if let Some(kind) = evidence.object_types.get(&handle) {
                if let Some(stats) = evidence.dynamic_classes.get_mut(kind) {
                    stats.decoded_graphical_source_handles += 1;
                }
            }
        }
    }

    // Materialize CadGroups.
    let mut groups = Vec::new();
    for (i, grp) in group_records.into_iter().enumerate() {
        let indices: Vec<usize> = grp
            .member_handles
            .iter()
            .filter_map(|mh| handle_to_top_index.get(mh).copied())
            .collect();
        if !indices.is_empty() {
            let name = dict_names
                .get(&grp.handle)
                .cloned()
                .filter(|n| !n.is_empty())
                .or_else(|| (!grp.name.is_empty()).then_some(grp.name))
                .unwrap_or_else(|| format!("Group {}", i + 1));
            groups.push(CadGroup {
                name,
                entity_indices: indices,
            });
        }
    }

    // Recursive block-aware per-layer entity counts (matches DXF parseDxfText semantics).
    fn count_layer_entities(
        entity: &CadEntity,
        parent_layer: Option<&str>,
        blocks: &HashMap<String, CadBlock>,
        depth: usize,
        counts: &mut HashMap<String, usize>,
    ) {
        let raw_layer = entity.layer();
        let effective = if raw_layer == "0" {
            parent_layer.unwrap_or("0")
        } else {
            raw_layer
        };
        if let CadEntity::Insert {
            block_name,
            insert_array,
            ..
        } = entity
        {
            if depth >= 16 {
                return;
            }
            if let Some(blk) = blocks.get(block_name) {
                let copies = insert_array
                    .as_ref()
                    .map(|a| (a.columns.max(1) as usize).saturating_mul(a.rows.max(1) as usize))
                    .unwrap_or(1)
                    .min(100_000);
                for _ in 0..copies.min(1) {
                    let mut local = HashMap::new();
                    for child in &blk.entities {
                        count_layer_entities(child, Some(effective), blocks, depth + 1, &mut local);
                    }
                    for (k, v) in local {
                        *counts.entry(k).or_insert(0) += v.saturating_mul(copies);
                    }
                }
            }
            return;
        }
        *counts.entry(effective.to_string()).or_insert(0) += 1;
    }

    let mut layer_counts: HashMap<String, usize> = HashMap::new();
    for e in &top_entities {
        count_layer_entities(e, None, &blocks, 0, &mut layer_counts);
    }
    for (lname, cnt) in layer_counts {
        if let Some(l) = layers
            .iter_mut()
            .find(|l| l.name.eq_ignore_ascii_case(&lname))
        {
            l.entity_count += cnt;
        } else {
            let rgb = aci_to_rgb(7);
            layers.push(CadLayer {
                name: lname,
                aci_color: 7,
                rgb,
                color_hex: format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
                visible: true,
                frozen: false,
                locked: false,
                linetype: "CONTINUOUS".to_string(),
                entity_count: cnt,
            });
        }
    }

    let mut warnings = Vec::new();
    if skipped_unknown > 0 {
        if !skipped_classes.is_empty() {
            let mut items: Vec<(String, usize)> = skipped_classes.into_iter().collect();
            items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let summary: String = items
                .iter()
                .take(6)
                .map(|(k, v)| format!("{k}×{v}"))
                .collect::<Vec<_>>()
                .join(", ");
            warnings.push(format!(
                "Skipped {skipped_unknown} unsupported/proxy DWG object(s) ({summary})."
            ));
        } else {
            warnings.push(format!(
                "Skipped {skipped_unknown} unsupported/proxy DWG object(s)."
            ));
        }
    }
    if skipped_errors > 0 {
        warnings.push(format!(
            "Skipped {skipped_errors} unreadable DWG record(s)."
        ));
    }

    DecodedObjects {
        source_curves: source_rows,
        evidence: {
            evidence.member_curves = source_curves;
            evidence
        },
        layers,
        blocks,
        entities: top_entities,
        groups,
        warnings,
    }
}

trait ReleaseR2007Ext {
    fn is_r2007_or_later(self) -> bool;
}
impl ReleaseR2007Ext for DwgRelease {
    fn is_r2007_or_later(self) -> bool {
        !matches!(self, DwgRelease::R2000 | DwgRelease::R2004)
    }
}

fn set_entity_layer(e: &mut CadEntity, new_layer: String) {
    match e {
        CadEntity::Line { layer, .. }
        | CadEntity::Polyline { layer, .. }
        | CadEntity::Circle { layer, .. }
        | CadEntity::Arc { layer, .. }
        | CadEntity::Ellipse { layer, .. }
        | CadEntity::Spline { layer, .. }
        | CadEntity::Point { layer, .. }
        | CadEntity::Text { layer, .. }
        | CadEntity::Face3D { layer, .. }
        | CadEntity::Insert { layer, .. }
        | CadEntity::Hatch { layer, .. } => *layer = new_layer,
    }
}
