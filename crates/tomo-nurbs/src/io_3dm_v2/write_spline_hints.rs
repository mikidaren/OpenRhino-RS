//! Opt-in reuse of authored homogeneous coordinates, never opaque records.
use super::*;

const SOURCE_LIMIT: usize = 64 * 1024 * 1024;
const POLE_LIMIT: usize = 128 * 1024;
const CURVE_LIMIT: usize = 4096;

/// Bounded original 3DM control coordinates, validated through the native
/// reader. These are not session data, and are not persisted with history.
/// Supply only the original archive for the document being exported.
pub struct Native3dmSourceCurveHints {
    units: u32,
    scale: f64,
    curves: BTreeMap<[u8; 16], SourceCurve>,
}

struct SourceCurve {
    degree: usize,
    closed: bool,
    knots: Vec<f64>,
    poles: ArchivePoles,
}

pub(super) struct ArchivePoles {
    pub(super) rational: bool,
    pub(super) coordinates: Vec<[f64; 4]>,
}

impl ArchivePoles {
    pub(super) fn matches(&self, curve: &NurbsCurve, scale: f64) -> bool {
        self.coordinates.len() == curve.control_points.len()
            && self.coordinates.iter().zip(&curve.control_points).all(|(h, cp)| {
                h[3].to_bits() == cp.weight.to_bits()
                    && [cp.pos.x, cp.pos.y, cp.pos.z]
                        .iter()
                        .zip(&h[..3])
                        .all(|(&v, &q)| v.to_bits() == ((q / h[3]) * scale).to_bits())
            })
    }
}

// This borrowed view contains only the checked array of a native spline,
// not its class header, saved bounds, user data or neighboring records.
struct CurveRecord<'a> {
    degree: usize,
    knots: Vec<f64>,
    rational: bool,
    values: &'a [u8],
}

impl CurveRecord<'_> {
    fn poles(&self) -> impl Iterator<Item = R<[f64; 4]>> + '_ {
        self.values
            .chunks_exact(if self.rational { 32 } else { 24 })
            .map(|p| {
                let mut r = Read(p);
                let (x, y, z) = (r.f64()?, r.f64()?, r.f64()?);
                let w = if self.rational { r.f64()? } else { 1. };
                if w <= 0. {
                    return Err(unsupported("nonpositive source curve weight"));
                }
                Ok([x, y, z, w])
            })
    }
}

fn wire_curve<'a>(data: Chunk<'a>) -> R<CurveRecord<'a>> {
    data.check(&[data.data])?;
    let mut r = Read(data.data);
    let version = r.byte()?;
    if !matches!(version, 0x10 | 0x11) {
        return Err(unsupported("source NURBS curve version"));
    }
    let rational = dim(&mut r)?;
    let (degree, count) = axis(r.u32()?, r.u32()?)?;
    r.take(56)?;
    let knots = knots(&mut r, degree, count)?;
    if r.u32()? as usize != count {
        return Err(bad("source curve pole count mismatch"));
    }
    let values = r.take(count * if rational { 32 } else { 24 })?;
    if version == 0x11 && r.byte()? > 1 {
        return Err(bad("invalid source curve friendly flag"));
    }
    r.done()?;
    Ok(CurveRecord { degree, knots, rational, values })
}

// Only called on a cold-validated archive, or a newly written archive after
// its normal cold read. Other table payloads are never inspected here.
fn visit_curves(
    bytes: &[u8],
    mut f: impl FnMut([u8; 16], Chunk<'_>) -> R<()>,
) -> R<()> {
    let mut archive = Read(bytes);
    archive.take(32)?;
    loop {
        let table = archive.chunk()?;
        if table.tag == 0x7fff {
            return Err(bad("source curve archive lacks its object table"));
        }
        if table.tag != write_container::OBJECT_TABLE {
            continue;
        }
        let mut records = Read(table.data);
        loop {
            let object = records.chunk()?;
            if object.tag == TABLE_END && object.value == 0 {
                return records.done();
            }
            if object.tag != 0x20008070 {
                return Err(bad("invalid source curve object framing"));
            }
            let mut body = Read(object.data);
            let kind = body.expect(0x82000071)?.value;
            if kind != 4 {
                continue;
            }
            object.check(&[])?;
            let (class_id, data) = class(body.expect(CLASS)?)?;
            if class_id != UUID_CURVE {
                continue;
            }
            let a = body.expect(0x02008072)?;
            a.check(&[a.data])?;
            let mut attributes = Read(a.data);
            if attributes.byte()? >> 4 != 2 {
                return Err(unsupported("source curve object attributes version"));
            }
            let id = attributes.bytes()?;
            if id == [0; 16] {
                return Err(bad("source curve lacks object UUID"));
            }
            body.end(0x8200007f)?;
            f(id, data)?;
        }
    }
}

fn same_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

impl Native3dmSourceCurveHints {
    pub(super) fn from_archive(bytes: &[u8]) -> R<Self> {
        if bytes.len() > SOURCE_LIMIT {
            return Err(unsupported("source curve archive exceeds 64 MiB"));
        }
        let cold = read_native_3dm(bytes)?;
        let units = cold.unit_system;
        let scale = brep_import::unit_scale(units)?;
        let mut authors = BTreeMap::new();
        for o in &cold.objects {
            if o.attributes.mode != 3 {
                if let Native3dmGeometry::Curve(Curve3D::NurbsCurve { curve }) = &o.geometry {
                    if authors.len() == CURVE_LIMIT {
                        return Err(unsupported("source curve hint object limit"));
                    }
                    if authors.insert(o.id, curve).is_some() {
                        return Err(bad("duplicate source curve UUID"));
                    }
                }
            }
        }
        let mut curves = BTreeMap::new();
        let mut total = 0usize;
        visit_curves(bytes, |id, chunk| {
            let Some(curve) = authors.remove(&id) else { return Ok(()); };
            let r = wire_curve(chunk)?;
            let count = curve.control_points.len();
            total = total
                .checked_add(count)
                .filter(|&n| n <= POLE_LIMIT)
                .ok_or_else(|| unsupported("source curve hint pole limit"))?;
            let mut coordinates = Vec::new();
            coordinates.try_reserve_exact(count)
                .map_err(|_| unsupported("source curve hint allocation failed"))?;
            for h in r.poles() {
                coordinates.push(h?);
            }
            let poles = ArchivePoles { rational: r.rational, coordinates };
            if r.degree != curve.degree
                || !same_bits(&r.knots, &curve.knots)
                || !poles.matches(curve, scale)
            {
                return Err(bad("source curve poles disagree with validated cold read"));
            }
            curves.insert(id, SourceCurve {
                degree: curve.degree, closed: curve.closed, knots: r.knots, poles
            });
            Ok(())
        })?;
        if !authors.is_empty() {
            return Err(bad("validated source curve missing native control array"));
        }
        Ok(Self { units, scale, curves })
    }

    pub(super) fn matching(
        &self,
        id: [u8; 16],
        units: u32,
        curve: &NurbsCurve,
    ) -> Option<&ArchivePoles> {
        let authored = self.curves.get(&id)?;
        (self.units == units
            && authored.degree == curve.degree
            && authored.closed == curve.closed
            && same_bits(&authored.knots, &curve.knots)
            && authored.poles.matches(curve, self.scale))
            .then_some(&authored.poles)
    }
}

/// Independent raw control-bit comparison after the new archive passed its
/// normal canonical cold read. No raw source class is used as output.
pub(super) fn verify_written(
    bytes: &[u8],
    mut expected: BTreeMap<[u8; 16], &ArchivePoles>,
) -> R<()> {
    if expected.is_empty() {
        return Ok(());
    }
    visit_curves(bytes, |id, chunk| {
        if let Some(before) = expected.remove(&id) {
            let r = wire_curve(chunk)?;
            let mut rows = r.poles();
            if r.rational != before.rational {
                return Err(bad("rewritten source curve rational flag changed"));
            }
            for original in &before.coordinates {
                let actual = rows.next().ok_or_else(|| bad("rewritten source curve lost poles"))??;
                if !same_bits(&actual, original) {
                    return Err(bad("rewritten source curve pole bits changed"));
                }
            }
            if rows.next().is_some() {
                return Err(bad("rewritten source curve has extra poles"));
            }
        }
        Ok(())
    })?;
    if !expected.is_empty() {
        return Err(bad("rewritten source curve lost object identity"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "write_spline_hints_tests.rs"]
mod tests;
