//! A source-coordinate view, not a route to a project entity or a checkpoint.
use super::*;

pub enum ArchiveLocal3dmGeometry {
    Line {
        points: [[f64; 3]; 2],
        native_domain: [f64; 2],
    },
    /// Spatial ON_PolylineCurve 1.0, in original vertex order.
    /// Parameters are the source values, not distances or normalized values.
    Polyline {
        points: Vec<[f64; 3]>,
        parameters: Vec<f64>,
        closed: bool,
        native_domain: [f64; 2],
    },
    /// Only nonrational clamped 3D v1.0 surfaces in this profile.
    /// OpenNURBS compact knot arrays are preserved, not rescaled.
    NurbsSurface {
        degree: [usize; 2],
        count: [usize; 2],
        native_knots: [Vec<f64>; 2],
        points_u_major: Vec<[f64; 3]>,
    },
}

/// Not a model/world frame, georeferencing, a placement, import permission,
/// or a context for interpreting unrepresented Settings. No Serde or session
/// conversions are provided. Coordinates are numeric source archive values.
pub struct ArchiveLocal3dmView {
    pub object_id: [u8; 16],
    pub layer_index: i32,
    pub unit_system: u32,
    pub source_settings_unrepresented: usize,
    pub geometry: ArchiveLocal3dmGeometry,
}

impl Native3dmLocalReference {
    pub fn peek_archive_local_geometry(&self, object_id: [u8; 16]) -> R<ArchiveLocal3dmView> {
        if object_id == [0; 16] {
            return Err(bad("missing local reference object UUID"));
        }
        let report = self.table_coverage();
        let unit_system = report
            .unit_details
            .as_ref()
            .ok_or_else(|| bad("missing local reference units"))?
            .unit_system;
        let source_settings_unrepresented = report
            .focus_tables
            .iter()
            .filter(|t| t.type_code == 0x1000_0015)
            .flat_map(|t| t.records.iter())
            .filter(|r| r.coverage == Native3dmRecordCoverage::Unrepresented)
            .count();
        // Intake has already verified object-ID uniqueness, base layer links,
        // type framing and supported standard userdata. The borrowed bytes have
        // not changed since that intake, and the new geometry is only a view.
        let mut top = Read(&self.original[32..]);
        top.expect(1)?;
        loop {
            let t = top.chunk()?;
            if t.tag == 0x7fff {
                return Err(unsupported("local reference object UUID not found"));
            }
            if t.tag != 0x1000_0013 {
                continue;
            }
            let mut table = Read(t.data);
            loop {
                let row = table.chunk()?;
                if row.tag == TABLE_END {
                    return Err(unsupported("local reference object UUID not found"));
                }
                if row.tag != 0x2000_8070 {
                    return Err(bad("unverified local reference object carrier"));
                }
                row.check(&[])?;
                let mut rr = Read(row.data);
                let kind = rr.expect(0x8200_0071)?.value;
                let class = rr.expect(CLASS)?;
                let attrs = rr.expect(0x0200_8072)?;
                attrs.check(&[attrs.data])?;
                let mut ar = Read(attrs.data);
                if ar.byte()? >> 4 != 2 {
                    return Err(unsupported("local reference object attributes version"));
                }
                if ar.bytes::<16>()? != object_id {
                    continue;
                }
                let layer_index = ar.i32()?;
                let mut cr = Read(class.data);
                let cid = cr.expect(0x2fffb)?;
                cid.check(&[cid.data])?;
                let cid = cid
                    .data
                    .try_into()
                    .map_err(|_| bad("local reference class UUID"))?;
                let data = cr.expect(CLASS_DATA)?;
                standard_user_strings::class_tail(&mut cr)?;
                return Ok(ArchiveLocal3dmView {
                    object_id,
                    layer_index,
                    unit_system,
                    source_settings_unrepresented,
                    geometry: decoded_view(cid, kind, data)?,
                });
            }
        }
    }
}

const POLYLINE: [u8; 16] = [
    0xe6, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
];

fn decoded_view(id: [u8; 16], kind: u64, data: Chunk<'_>) -> R<ArchiveLocal3dmGeometry> {
    const LINE: [u8; 16] = [
        0xdb, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
    ];
    if !matches!((id, kind), (LINE, 4) | (POLYLINE, 4) | (UUID_SURFACE, 8)) {
        return Err(unsupported("local reference geometry view class"));
    }
    data.check(&[data.data])?;
    let mut p = Read(data.data);
    if p.byte()? != 0x10 {
        return Err(unsupported("local reference geometry view class version"));
    }
    let xyz = |p: &mut Read<'_>| -> R<[f64; 3]> { Ok([p.f64()?, p.f64()?, p.f64()?]) };
    if id == LINE {
        let points = [xyz(&mut p)?, xyz(&mut p)?];
        let native_domain = [p.f64()?, p.f64()?];
        if p.i32()? != 3 || points[0] == points[1] || native_domain[0] >= native_domain[1] {
            return Err(unsupported("invalid local reference line profile"));
        }
        p.done()?;
        return Ok(ArchiveLocal3dmGeometry::Line {
            points,
            native_domain,
        });
    }
    if id == POLYLINE {
        return decode_polyline_view(p);
    }
    if dim(&mut p)? {
        return Err(unsupported("rational surface local reference view"));
    }
    let order_u = p.u32()?;
    let order_v = p.u32()?;
    let count_u = p.u32()?;
    let count_v = p.u32()?;
    let (du, nu) = axis(order_u, count_u)?;
    let (dv, nv) = axis(order_v, count_v)?;
    let total = nu
        .checked_mul(nv)
        .filter(|&n| n <= 65_536)
        .ok_or_else(|| unsupported("local reference surface control net budget"))?;
    // Same canonical archive fields as geom(); these legacy bounds are not
    // used to replace or fit source geometry.
    p.take(56)?;
    let ku = knots(&mut p, du, nu)?;
    let kv = knots(&mut p, dv, nv)?;
    if p.u32()? as usize != total || total > p.0.len() / 24 {
        return Err(bad("local reference surface control net length"));
    }
    let mut points_u_major = Vec::with_capacity(total);
    for _ in 0..total {
        points_u_major.push(xyz(&mut p)?);
    }
    p.done()?;
    Ok(ArchiveLocal3dmGeometry::NurbsSurface {
        degree: [du, dv],
        count: [nu, nv],
        native_knots: [ku[1..ku.len() - 1].to_vec(), kv[1..kv.len() - 1].to_vec()],
        points_u_major,
    })
}

fn decode_polyline_view(mut p: Read<'_>) -> R<ArchiveLocal3dmGeometry> {
    let count = p.u32()? as usize;
    if !(2..=65_536).contains(&count) || count > p.0.len() / 24 {
        return Err(bad("local reference polyline point count"));
    }
    let mut points = Vec::with_capacity(count);
    let mut seen = BTreeSet::new();
    let mut first = None;
    let mut closed = false;
    for i in 0..count {
        let pt = [p.f64()?, p.f64()?, p.f64()?];
        // Equality is exact; signed zero is geometrically the same coordinate.
        // Keep the original bit pattern in the returned source point.
        let point_key = pt.map(|v| if v == 0.0 { 0 } else { v.to_bits() });
        if i == 0 {
            first = Some(point_key);
        } else if i + 1 == count && Some(point_key) == first && count >= 4 {
            closed = true;
            points.push(pt);
            continue;
        }
        if !seen.insert(point_key) {
            return Err(unsupported("repeated local reference polyline vertex"));
        }
        points.push(pt);
    }
    if p.u32()? as usize != count || count > p.0.len() / 8 {
        return Err(bad("local reference polyline parameter count"));
    }
    let mut parameters = Vec::with_capacity(count);
    for _ in 0..count {
        let t = p.f64()?;
        if parameters.last().is_some_and(|last| t <= *last) {
            return Err(bad(
                "local reference polyline parameters must strictly increase",
            ));
        }
        parameters.push(t);
    }
    if p.i32()? != 3 {
        return Err(unsupported("local reference polyline requires dimension 3"));
    }
    p.done()?;
    Ok(ArchiveLocal3dmGeometry::Polyline {
        points,
        native_domain: [parameters[0], parameters[count - 1]],
        parameters,
        closed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires independent public McNeel Line and NURBS Surface fixtures"]
    fn independently_authored_v7_v8_selected_archive_local_line_polyline_and_surface() {
        let line_dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_DIR").expect("Line fixture directory"),
        );
        let surface_dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_USERSTRINGS_FOUR_DIR")
                .expect("NURBS fixture directory"),
        );
        for v in [7, 8] {
            for (name, dir) in [
                (format!("v{v}-geometry.3dm"), &line_dir),
                (format!("NurbsSurface-v{v}-geometry.3dm"), &surface_dir),
                (format!("PolylineCurve-v{v}-geometry.3dm"), &surface_dir),
            ] {
                let source = std::fs::read(dir.join(&name)).unwrap();
                let local = open_native_3dm_local_reference(source.clone()).unwrap();
                let (owner, _) = local.standard_text_owner_counts().next().unwrap();
                assert!(local.peek_archive_local_geometry([0; 16]).is_err());
                let mut unknown = owner.id;
                unknown[0] ^= 0xff;
                assert!(local.peek_archive_local_geometry(unknown).is_err());
                let view = local.peek_archive_local_geometry(owner.id);
                let view = view.unwrap();
                assert_eq!(view.object_id, owner.id);
                assert_eq!(view.unit_system, 4);
                assert_eq!(view.source_settings_unrepresented, 15);
                match view.geometry {
                    ArchiveLocal3dmGeometry::Line {
                        points,
                        native_domain,
                    } => {
                        assert!(name.starts_with('v'));
                        assert_eq!(points, [[0., 0., 0.], [2., 0., 0.]]);
                        assert_eq!(native_domain, [0., 2.]);
                    }
                    ArchiveLocal3dmGeometry::Polyline {
                        points,
                        parameters,
                        closed,
                        native_domain,
                    } => {
                        assert!(name.starts_with("PolylineCurve"));
                        assert!(!closed);
                        assert_eq!(points, [[0., 0., 0.], [2., 0., 0.], [2., 1., 1.]]);
                        assert_eq!(parameters, [0., 1., 2.]);
                        assert_eq!(native_domain, [0., 2.]);
                    }
                    ArchiveLocal3dmGeometry::NurbsSurface {
                        degree,
                        count,
                        native_knots,
                        points_u_major,
                    } => {
                        assert!(name.starts_with("NurbsSurface"));
                        assert_eq!(degree, [1, 1]);
                        assert_eq!(count, [2, 2]);
                        assert_eq!(native_knots, [vec![0., 2.23606797749979], vec![0., 1.]]);
                        assert_eq!(
                            points_u_major,
                            vec![[0., 0., 0.], [0., 1., 0.], [2., 0., 0.], [2., 1., 1.]]
                        );
                    }
                }
                assert!(local.into_original_archive() == source);
                assert!(prepare_native_3dm_document(&source).is_err());
            }
        }
    }

    #[test]
    #[ignore = "requires independent public McNeel V7/V8 closed PolylineCurve fixtures"]
    fn independently_authored_v7_v8_selected_archive_local_closed_polyline() {
        let dir = std::path::PathBuf::from(
            std::env::var_os("TOMO3D_SYNTHETIC_CLOSED_POLYLINE_DIR").expect("fixture directory"),
        );
        for v in [7, 8] {
            let raw = std::fs::read(dir.join(format!("closed-v{v}.3dm"))).unwrap();
            let reference = open_native_3dm_local_reference(raw.clone()).unwrap();
            let (o, _) = reference.standard_text_owner_counts().next().unwrap();
            let view = reference.peek_archive_local_geometry(o.id).unwrap();
            let ArchiveLocal3dmGeometry::Polyline {
                points,
                parameters,
                closed,
                native_domain,
            } = view.geometry
            else {
                panic!("not the native source polyline")
            };
            assert!(closed);
            assert_eq!(
                points,
                [[0., 0., 0.], [2., 0., 0.], [2., 1., 1.], [0., 0., 0.]]
            );
            assert_eq!(parameters, [0., 1., 2., 3.]);
            assert_eq!(native_domain, [0., 3.]);
            assert!(reference.into_original_archive() == raw);
            assert!(prepare_native_3dm_document(&raw).is_err());
        }
    }

    fn polyline_record(points: &[[f64; 3]], parameters: &[f64], dim: i32) -> Vec<u8> {
        let mut payload = vec![0x10];
        payload.extend((points.len() as u32).to_le_bytes());
        for point in points {
            for coordinate in point {
                payload.extend(coordinate.to_le_bytes());
            }
        }
        payload.extend((parameters.len() as u32).to_le_bytes());
        for t in parameters {
            payload.extend(t.to_le_bytes());
        }
        payload.extend(dim.to_le_bytes());
        let mut bytes = CLASS_DATA.to_le_bytes().to_vec();
        bytes.extend(((payload.len() + 4) as u64).to_le_bytes());
        bytes.extend(&payload);
        bytes.extend(crc32(&[&payload]).to_le_bytes());
        bytes
    }

    fn read_polyline_record(payload: &[u8]) -> R<ArchiveLocal3dmGeometry> {
        decoded_view(POLYLINE, 4, Read(payload).expect(CLASS_DATA)?)
    }

    #[test]
    fn archive_local_polyline_preserves_nonuniform_knots_and_rejects_invalid_points_or_parameters()
    {
        let a = [0., 0., 0.];
        let b = [2., 0., 0.];
        let c = [2., 1., 1.];
        let raw = polyline_record(&[a, b, c], &[-2., -1.75, 6.], 3);
        let ArchiveLocal3dmGeometry::Polyline {
            parameters,
            native_domain,
            closed,
            ..
        } = read_polyline_record(&raw).unwrap()
        else {
            panic!("not a polyline")
        };
        assert_eq!(parameters, [-2., -1.75, 6.]);
        assert_eq!(native_domain, [-2., 6.]);
        assert!(!closed);
        for bad in [
            polyline_record(&[a, b, b], &[0., 1., 2.], 3), // zero segment
            polyline_record(&[a, b, a, c], &[0., 1., 2., 3.], 3), // interior repeated point
            polyline_record(&[a, b, a], &[0., 1., 2.], 3), // only two distinct closed points
            polyline_record(&[a, b, c, [-0., -0., 0.], b], &[0., 1., 2., 3., 4.], 3),
            polyline_record(&[a, b, c], &[0., 0., 2.], 3),
            polyline_record(&[a, b, c], &[0., 2., 1.], 3),
            polyline_record(&[a, b, c], &[0., 1.], 3),
            polyline_record(&[a, b, c], &[0., 1., f64::NAN], 3),
            polyline_record(&[a, b, c], &[0., 1., 2.], 2),
        ] {
            assert!(read_polyline_record(&bad).is_err());
        }
        let mut crc_bad = raw;
        let end = crc_bad.len() - 1;
        crc_bad[end] ^= 1;
        assert!(read_polyline_record(&crc_bad).is_err());
    }
}
