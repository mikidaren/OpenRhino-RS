//! AC1024/AC1027/AC1032 reader for supplied, already-plain native object records.
//! Record decoding is not full DWG file loading; no protected header or page is read.
//! Open Design Specification for .dwg files, object framing and object layouts (§20).
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{Curve3D, ParameterRange};

pub mod object_directory;
pub mod public_blocks;
pub mod public_metadata;
pub mod public_manifest;
pub mod public_block_manifest;
pub mod public_receipt;
pub mod section_directory;
mod section_lz;
mod spline;
mod ellipse;
pub use ellipse::DwgEllipse;
pub use spline::DwgSpline;

use object_directory::{
    CompleteLogicalSelection, DwgUnitsPolicy, LogicalAdmission, LogicalDirectoryError,
    LogicalDirectoryInventory, PlainLogicalDirectoryInput,
};
use section_directory::{PublicSectionCodec, VerifiedPublicDwgSections, VerifiedPublicSection};
use section_lz::{append_ac18_page, append_ac21_page, SectionLzError};

/// Decode exactly one verified public section into its logical byte order.
/// This takes a proof for separately supplied public pages, not a DWG file,
/// and does not remove, decrypt, or infer archive protection.
pub fn read_public_dwg_section(
    section: &VerifiedPublicSection<'_>,
) -> Result<Vec<u8>, DwgNativeError> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(section.decoded_len())
        .map_err(|_| DwgNativeError::ResourceLimit)?;
    for page in section.pages() {
        let range = page.logical_range();
        if range.start != bytes.len() || range.end > section.decoded_len() {
            return Err(DwgNativeError::Malformed(
                "inconsistent verified DWG page range",
            ));
        }
        match page.codec() {
            PublicSectionCodec::Stored => bytes.extend_from_slice(page.bytes()),
            PublicSectionCodec::Ac18Lz77 => {
                append_ac18_page(
                    page.bytes(),
                    page.decoded_len(),
                    section.decoded_len(),
                    &mut bytes,
                )
                .map_err(|err| match err {
                    SectionLzError::InputLimit
                    | SectionLzError::OutputLimit
                    | SectionLzError::Allocation => DwgNativeError::ResourceLimit,
                    _ => DwgNativeError::Malformed("invalid public AC18 compressed page"),
                })?;
            }
            PublicSectionCodec::Ac21Lz77 => {
                append_ac21_page(
                    page.bytes(),
                    page.decoded_len(),
                    section.decoded_len(),
                    &mut bytes,
                )
                .map_err(|err| match err {
                    SectionLzError::InputLimit
                    | SectionLzError::OutputLimit
                    | SectionLzError::Allocation => DwgNativeError::ResourceLimit,
                    _ => DwgNativeError::Malformed("invalid public AC21 compressed page"),
                })?;
            }
            PublicSectionCodec::Other => {
                return Err(DwgNativeError::Unsupported("unknown public DWG page codec"));
            }
        }
        if bytes.len() != range.end {
            return Err(DwgNativeError::Malformed(
                "public DWG page output length mismatch",
            ));
        }
    }
    if bytes.len() != section.decoded_len() {
        return Err(DwgNativeError::Malformed(
            "public DWG section output length mismatch",
        ));
    }
    Ok(bytes)
}
/// Identifiers from the independently validated origin of one public
/// payload. Numeric section IDs alone do not imply section roles.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PublicDwgObjectSections {
    pub handles: u32,
    pub objects: u32,
    /// Original INSUNITS if the public drawing metadata supplied it.
    pub source_insunits: Option<u16>,
}

fn process_verified_public_objects<T>(
    sections: &VerifiedPublicDwgSections<'_>,
    object_sections: PublicDwgObjectSections,
    units: DwgUnitsPolicy,
    run: impl FnOnce(PlainLogicalDirectoryInput<'_>, DwgUnitsPolicy) -> Result<T, LogicalDirectoryError>,
) -> Result<T, LogicalDirectoryError> {
    if object_sections.handles == object_sections.objects {
        return Err(LogicalDirectoryError::Malformed(
            "DWG section roles cannot alias",
        ));
    }
    let handles =
        sections
            .section(object_sections.handles)
            .ok_or(LogicalDirectoryError::Malformed(
                "missing public DWG Handles section",
            ))?;
    let objects =
        sections
            .section(object_sections.objects)
            .ok_or(LogicalDirectoryError::Malformed(
                "missing public DWG Objects section",
            ))?;
    let handles = read_public_dwg_section(handles).map_err(LogicalDirectoryError::RecordSet)?;
    let objects = read_public_dwg_section(objects).map_err(LogicalDirectoryError::RecordSet)?;
    run(
        PlainLogicalDirectoryInput {
            admission: LogicalAdmission::VerifiedUnprotected,
            version: sections.version(),
            handles: &handles,
            objects: &objects,
            source_insunits: object_sections.source_insunits,
        },
        units,
    )
}

/// Strict read of externally verified public sections, not a raw DWG import.
/// No object is admitted if the supplied section inventory is incomplete.
pub fn read_verified_public_dwg_objects(
    sections: &VerifiedPublicDwgSections<'_>,
    object_sections: PublicDwgObjectSections,
    units: DwgUnitsPolicy,
) -> Result<CompleteLogicalSelection, LogicalDirectoryError> {
    process_verified_public_objects(
        sections,
        object_sections,
        units,
        object_directory::read_plain_logical_directory,
    )
}

/// Diagnostic counterpart to the strict public-section read; does not imply
/// that the original drawing or unsupported objects were reconstructed.
pub fn inspect_verified_public_dwg_objects(
    sections: &VerifiedPublicDwgSections<'_>,
    object_sections: PublicDwgObjectSections,
    units: DwgUnitsPolicy,
) -> Result<LogicalDirectoryInventory, LogicalDirectoryError> {
    process_verified_public_objects(
        sections,
        object_sections,
        units,
        object_directory::inspect_plain_logical_directory,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DwgVersion {
    R2010,
    R2013,
    R2018,
}
/// Conservative misuse guard, not a file-type or protection proof.
/// Only the leading six bytes are observed. Unknown version-like signatures
/// are deliberately refused by public logical transport and record APIs.
fn raw_container_signature(bytes: &[u8]) -> bool {
    bytes
        .get(..6)
        .is_some_and(|h| &h[..2] == b"AC" && h[2..].iter().all(u8::is_ascii_digit))
}
impl TryFrom<&[u8]> for DwgVersion {
    type Error = DwgNativeError;
    /// An exact six-byte release signature, not evidence of a decoded drawing.
    fn try_from(signature: &[u8]) -> Result<Self, Self::Error> {
        match signature {
            b"AC1024" => Ok(Self::R2010),
            b"AC1027" => Ok(Self::R2013),
            b"AC1032" => Ok(Self::R2018),
            _ => Err(DwgNativeError::UnsupportedVersion),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DwgNativeError {
    UnsupportedVersion,
    WholeFileNotSupported,
    Unsupported(&'static str),
    Malformed(&'static str),
    Checksum(&'static str),
    ResourceLimit,
}
// Whole drawing intake is distinct from per-page decompression or geometry
// expansion. The limits apply to public unprotected data, not admission checks.
pub const MAX_DWG_SOURCE_BYTES: usize = 128 * 1024 * 1024;
const MAX_LOGICAL_OBJECT_BYTES: usize = 128 * 1024 * 1024;
const MAX_LOGICAL_HANDLES_BYTES: usize = 16 * 1024 * 1024;
const MAX_LOGICAL_RECORDS: usize = 512_000;
// LWPOLYLINE array entries and SPLINE scalar data cost actual decoded work,
// independently of compact source encodings. Do not charge a per-drawing
// 32k cap against ordinary drawings made up of many moderate entities.
const MAX_LOGICAL_ARRAY_VALUES: usize = 16_000_000;

type R<T> = Result<T, DwgNativeError>;
use DwgNativeError::{Malformed as Bad, Unsupported as Uns};
struct Read<'a> {
    b: &'a [u8],
    i: usize,
}
impl<'a> Read<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, i: 0 }
    }
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let s = self
            .b
            .get(self.i..)
            .and_then(|b| b.get(..n))
            .ok_or(Bad("truncated data"))?;
        self.i += n;
        Ok(s)
    }
    fn byte(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    fn unsigned_modular(&mut self) -> R<u64> {
        let mut v = 0;
        for i in 0..10 {
            let b = self.byte()?;
            let last = b & 128 == 0;
            let n = (b & 127) as u64;
            if i == 9 && n > 1 {
                return Err(Bad("modular integer overflow"));
            }
            v |= n << (7 * i);
            if last {
                return Ok(v);
            }
        }
        Err(Bad("unterminated modular integer"))
    }
}
fn size(x: u64) -> R<usize> {
    usize::try_from(x).map_err(|_| DwgNativeError::ResourceLimit)
}
fn crc16(data: &[u8]) -> u16 {
    let mut x = 0xc0c1u16;
    for &v in data {
        x ^= v as u16;
        for _ in 0..8 {
            x = (x >> 1) ^ (0xa001 & 0u16.wrapping_sub(x & 1))
        }
    }
    x
}
struct Bits<'a> {
    b: &'a [u8],
    i: usize,
    end: usize,
}
impl Bits<'_> {
    fn take(&mut self, n: usize) -> R<u64> {
        if n > 64 || n > self.end - self.i {
            return Err(Bad("bit stream exhausted"));
        }
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | ((self.b[self.i / 8] >> (7 - self.i % 8)) & 1) as u64;
            self.i += 1
        }
        Ok(v)
    }
    fn bytes<const N: usize>(&mut self) -> R<[u8; N]> {
        let mut a = [0; N];
        for v in &mut a {
            *v = self.take(8)? as u8
        }
        Ok(a)
    }
    fn pair(&mut self) -> R<u8> {
        Ok(self.take(2)? as u8)
    }
    fn bs(&mut self) -> R<u16> {
        Ok(match self.pair()? {
            0 => u16::from_le_bytes(self.bytes()?),
            1 => self.take(8)? as u16,
            2 => 0,
            _ => 256,
        })
    }
    fn bl(&mut self) -> R<u32> {
        match self.pair()? {
            0 => Ok(u32::from_le_bytes(self.bytes()?)),
            1 => Ok(self.take(8)? as u32),
            2 => Ok(0),
            _ => Err(Bad("invalid bitlong")),
        }
    }
    fn rd(&mut self) -> R<f64> {
        let x = f64::from_le_bytes(self.bytes()?);
        if x.is_finite() {
            Ok(x)
        } else {
            Err(Bad("nonfinite coordinate"))
        }
    }
    fn bd(&mut self) -> R<f64> {
        match self.pair()? {
            0 => self.rd(),
            1 => Ok(1.),
            2 => Ok(0.),
            _ => Err(Bad("invalid bitdouble")),
        }
    }
    fn dd(&mut self, default: f64) -> R<f64> {
        let mut a = default.to_le_bytes();
        match self.pair()? {
            0 => {}
            1 => a[..4].copy_from_slice(&self.bytes::<4>()?),
            2 => {
                a[4..6].copy_from_slice(&self.bytes::<2>()?);
                a[..4].copy_from_slice(&self.bytes::<4>()?)
            }
            _ => a = self.bytes()?,
        }
        let x = f64::from_le_bytes(a);
        if !x.is_finite() {
            return Err(Bad("nonfinite coordinate"));
        }
        Ok(x)
    }
    fn handle(&mut self) -> R<(u8, u64)> {
        let t = self.take(8)? as u8;
        let n = t & 15;
        if n > 8 {
            return Err(Bad("handle size"));
        }
        Ok((t >> 4, self.take(n as usize * 8)?))
    }
    fn ot(&mut self) -> R<u16> {
        Ok(match self.pair()? {
            0 => self.take(8)? as u16,
            1 => 0x1f0 + self.take(8)? as u16,
            _ => u16::from_le_bytes(self.bytes()?),
        })
    }
}
/// Authored native curve data. Circular/polyline OCS is restricted to +Z;
/// SPLINE control points are WCS and retain all three coordinates.
#[derive(Debug, PartialEq)]
pub enum DwgAnalyticCurve {
    Spline(DwgSpline),
    /// WCS center and semi-major vector, plane normal and native parameter interval.
    Ellipse(DwgEllipse),
    /// Authored point coordinates and signed per-vertex bulges (tan(sweep/4)):
    /// a curved span is NOT approximated by a straight polyline edge.
    LwPolyline(DwgLwPolyline),

    Line {
        start: [f64; 3],
        end: [f64; 3],
    },
    Circle {
        center: [f64; 3],
        radius: f64,
    },
    Arc {
        center: [f64; 3],
        radius: f64,
        start_angle: f64,
        end_angle: f64,
    },
}
#[derive(Debug, PartialEq)]
pub struct DwgLwPolyline {
    pub vertices: Vec<[f64; 2]>,
    pub closed: bool,
    pub continuous_linetype: bool,
    /// Source OCS is constrained to positive world Z in this reader.
    pub elevation: f64,
    pub constant_width: Option<f64>,
    /// Empty if not stored; otherwise one authored entry per vertex.
    pub bulges: Vec<f64>,
    pub vertex_ids: Vec<u32>,
    pub widths: Vec<[f64; 2]>,
}
fn lwpolyline(r: &mut Bits<'_>, budget: &mut usize) -> R<DwgAnalyticCurve> {
    let flags = r.bs()?;
    if flags & !0x73f != 0 {
        return Err(Uns("unrecognized LWPOLYLINE flag"));
    }
    let width = |r: &mut Bits<'_>| -> R<f64> {
        let v = r.bd()?;
        if v < 0. {
            Err(Bad("negative LWPOLYLINE width"))
        } else {
            Ok(v)
        }
    };
    let constant_width = if flags & 4 != 0 {
        Some(width(r)?)
    } else {
        None
    };
    let elevation = if flags & 8 != 0 { r.bd()? } else { 0. };
    if flags & 2 != 0 && r.bd()? != 0. {
        return Err(Uns("nonzero LWPOLYLINE thickness"));
    }
    if flags & 1 != 0 && [r.bd()?, r.bd()?, r.bd()?] != [0., 0., 1.] {
        return Err(Uns("non-world-Z LWPOLYLINE extrusion"));
    }
    let count = r.bl()? as usize;
    if count < 2 {
        return Err(Bad("LWPOLYLINE requires at least two vertices"));
    }
    if count > *budget {
        return Err(DwgNativeError::ResourceLimit);
    }
    *budget -= count;
    let mut counts = [0; 3];
    for (i, mask) in [16, 1024, 32].into_iter().enumerate() {
        if flags & mask != 0 {
            counts[i] = r.bl()? as usize;
            if counts[i] != count {
                return Err(Uns("incomplete per-vertex LWPOLYLINE array"));
            }
        }
    }
    // Four bits is the absolute minimum for each DD coordinate pair after the first.
    if r.end - r.i < 128 + (count - 1) * 4 + counts[0] * 2 + counts[1] * 2 + counts[2] * 4 {
        return Err(Bad("LWPOLYLINE truncated arrays"));
    }
    let mut vertices = Vec::with_capacity(count);
    let mut p = [r.rd()?, r.rd()?];
    vertices.push(p);
    for _ in 1..count {
        p = [r.dd(p[0])?, r.dd(p[1])?];
        vertices.push(p)
    }
    let bulges = (0..counts[0]).map(|_| r.bd()).collect::<R<Vec<_>>>()?;
    let vertex_ids = (0..counts[1]).map(|_| r.bl()).collect::<R<Vec<_>>>()?;
    let widths = (0..counts[2])
        .map(|_| Ok([width(r)?, width(r)?]))
        .collect::<R<Vec<_>>>()?;
    Ok(DwgAnalyticCurve::LwPolyline(DwgLwPolyline {
        vertices,
        closed: flags & 512 != 0,
        continuous_linetype: flags & 256 != 0,
        elevation,
        constant_width,
        bulges,
        vertex_ids,
        widths,
    }))
}
#[derive(Debug, PartialEq)]
pub struct DwgCurveEntity {
    pub handle: u64,
    pub layer_handle: u64,
    pub curve: DwgAnalyticCurve,
}
fn entity(
    version: DwgVersion,
    kind: u16,
    handle: u64,
    total_bits: usize,
    r: &mut Bits<'_>,
    vertex_budget: &mut usize,
) -> R<DwgCurveEntity> {
    if r.handle()? != (0, handle) {
        return Err(Bad("entity handle does not match object map"));
    }
    if r.bs()? != 0 || r.take(1)? != 0 {
        return Err(Uns("entity extended data or preview graphics"));
    }
    match r.pair()? {
        0 => return Err(Uns("block or explicitly owned entity")),
        1 => return Err(Uns("paper-space entity")),
        2 => {}
        _ => return Err(Bad("reserved entity owner mode")),
    }
    if r.pair()? != 2 || r.take(1)? != 1 {
        return Err(Uns("entity reactors or extension dictionary"));
    }
    if version != DwgVersion::R2010 && r.take(1)? != 0 {
        return Err(Uns("entity data store"));
    }
    if r.bs()? > 511 {
        return Err(Uns("entity extended color encoding"));
    }
    r.bd()?;
    if r.take(6)? != 0 || r.take(8)? != 0 || r.take(3)? != 0 {
        return Err(Uns("entity nondefault styles"));
    }
    r.bs()?;
    r.take(8)?;
    let curve = if kind == 0x4d {
        lwpolyline(r, vertex_budget)?
    } else if kind == 0x23 {
        DwgAnalyticCurve::Ellipse(ellipse::read(r)?)
    } else if kind == 0x24 {
        DwgAnalyticCurve::Spline(spline::read(r, version, vertex_budget)?)
    } else {
        let points = if kind == 19 {
            let zero = r.take(1)? != 0;
            let x = r.rd()?;
            let xx = r.dd(x)?;
            let y = r.rd()?;
            let yy = r.dd(y)?;
            let (z, zz) = if zero {
                (0., 0.)
            } else {
                let z = r.rd()?;
                (z, r.dd(z)?)
            };
            Some(([x, y, z], [xx, yy, zz]))
        } else {
            None
        };
        let circular = if kind != 19 {
            let center = [r.bd()?, r.bd()?, r.bd()?];
            let radius = r.bd()?;
            if radius <= 0. {
                return Err(Bad("nonpositive radius"));
            }
            Some((center, radius))
        } else {
            None
        };
        if r.take(1)? != 1 && r.bd()? != 0. {
            return Err(Uns("entity nonzero thickness"));
        }
        if r.take(1)? != 1 && [r.bd()?, r.bd()?, r.bd()?] != [0., 0., 1.] {
            return Err(Uns("entity nondefault extrusion"));
        }
        match (points, circular) {
            (Some((start, end)), None) => DwgAnalyticCurve::Line { start, end },
            (None, Some((center, radius))) if kind == 18 => {
                DwgAnalyticCurve::Circle { center, radius }
            }
            (None, Some((center, radius))) if kind == 17 => {
                let start_angle = r.bd()?;
                let end_angle = r.bd()?;
                if !(0.0..=std::f64::consts::TAU).contains(&start_angle)
                    || !(0.0..=std::f64::consts::TAU).contains(&end_angle)
                    || start_angle == end_angle
                    || (end_angle - start_angle).abs() == std::f64::consts::TAU
                {
                    return Err(Uns("noncanonical or coincident arc angles"));
                }
                DwgAnalyticCurve::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                }
            }
            _ => return Err(Uns("entity kind")),
        }
    };
    if r.take(1)? != 0 {
        return Err(Uns("entity string stream"));
    }
    if r.i != r.end {
        return Err(Bad("entity handle boundary"));
    }
    r.end = total_bits;
    let (kind, layer_handle) = r.handle()?;
    if kind != 5 || layer_handle == 0 {
        return Err(Uns("entity nonabsolute layer reference"));
    }
    if r.end - r.i >= 8 {
        return Err(Bad("trailing entity handles"));
    }
    Ok(DwgCurveEntity {
        handle,
        layer_handle,
        curve,
    })
}
fn object_record<'a>(objects: &'a [u8], off: usize) -> R<(usize, Bits<'a>, usize)> {
    let mut r = Read::new(objects.get(off..).ok_or(Bad("object start offset"))?);
    let s = u16::from_le_bytes(r.take(2)?.try_into().map_err(|_| Bad("truncated object length"))?);
    let mut n = usize::from(s & 0x7fff);
    if s & 0x8000 != 0 {
        let q = u16::from_le_bytes(r.take(2)?.try_into().map_err(|_| Bad("truncated object length high"))?);
        if q & 0x8000 != 0 {
            return Err(Uns("large modular object size"));
        }
        n |= usize::from(q) << 15
    }
    let tail = size(r.unsigned_modular()?)?;
    let body = r.take(n)?;
    let before_crc = r.i;
    let crc = u16::from_le_bytes(r.take(2)?.try_into().map_err(|_| Bad("truncated object crc"))?);
    if crc16(&r.b[..before_crc]) != crc {
        return Err(DwgNativeError::Checksum("object record"));
    }
    let total = n.checked_mul(8).ok_or(DwgNativeError::ResourceLimit)?;
    let end = total
        .checked_sub(tail)
        .ok_or(Bad("negative object data size"))?;
    Ok((off + r.i, Bits { b: body, i: 0, end }, total))
}
/// A complete plain object record (modular length, handle stream length, object,
/// CRC). The caller supplies the native object-map handle, not an array index.
pub struct PlainDwgRecord<'a> {
    pub handle: u64,
    pub bytes: &'a [u8],
}

/// Units must come from validated drawing metadata or an explicit caller
/// policy; this API never guesses units from geometry, layer names or version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DwgUnits {
    Metres,
    Millimetres,
    Inches,
    Feet,
}

#[derive(Debug, PartialEq)]
pub struct DwgNativeLayer {
    pub handle: u64,
    pub name: String,
    pub layer_control: u64,
    pub flags: u16,
    pub color_index: u16,
    pub color_value: u32,
}

#[derive(Debug, PartialEq)]
pub struct DwgExactEntity {
    /// Original native fields, including polyline bulges and authored widths,
    /// always stay in source units; 'curves' are analytic centrelines in metres.
    pub source: DwgCurveEntity,
    pub curves: Vec<Curve3D>,
}

#[derive(Debug, PartialEq)]
pub struct PlainDwgSelection {
    pub version: DwgVersion,
    pub source_units: DwgUnits,
    pub layers: BTreeMap<u64, DwgNativeLayer>,
    pub entities: Vec<DwgExactEntity>,
}

fn layer(version: DwgVersion, handle: u64, r: &mut Bits<'_>, total: usize) -> R<DwgNativeLayer> {
    if r.handle()? != (0, handle) {
        return Err(Bad("layer handle mismatch"));
    }
    if r.bs()? != 0 || r.bl()? != 0 {
        return Err(Uns("extended or reactor-owned layer"));
    }
    let xdic = r.take(1)? == 0;
    if version != DwgVersion::R2010 && r.take(1)? != 0 {
        return Err(Uns("layer data store"));
    }
    if r.bs()? != 0 {
        return Err(Uns("external reference layer"));
    }
    let flags = r.bs()?;
    let color_index = r.bs()?;
    let color_value = r.bl()?;
    if r.take(8)? != 0 {
        return Err(Uns("named or book color on layer"));
    }
    let string_start = r.i;
    let count = usize::from(r.bs()?);
    if !(1..=255).contains(&count) {
        return Err(Bad("invalid layer name length"));
    }
    let units = (0..count)
        .map(|_| r.bytes().map(u16::from_le_bytes))
        .collect::<R<Vec<_>>>()?;
    let name = String::from_utf16(&units).map_err(|_| Bad("invalid UTF-16 layer name"))?;
    if name.chars().any(char::is_control) {
        return Err(Bad("layer name contains a control character"));
    }
    let string_bits = r.i - string_start;
    if usize::from(u16::from_le_bytes(r.bytes()?)) != string_bits || r.take(1)? != 1 || r.i != r.end
    {
        return Err(Bad("layer string boundary"));
    }
    r.end = total;
    let (code, layer_control) = r.handle()?;
    if code != 4 || layer_control == 0 {
        return Err(Uns("nonabsolute LAYER_CONTROL handle"));
    }
    if xdic && !matches!(r.handle()?, (3, 1..)) {
        return Err(Bad("layer extension dictionary handle"));
    }
    // Require a local layer, no XREF traversal. Style resources are not imported.
    if r.handle()? != (5, 0) {
        return Err(Uns("external layer reference"));
    }
    for _ in 0..3 {
        if r.handle()?.0 != 5 {
            return Err(Uns("relative layer style handle"));
        }
    }
    if r.end - r.i >= 8 && r.handle()? != (5, 0) {
        return Err(Uns("unrecognized layer handle"));
    }
    if r.end - r.i >= 8 {
        return Err(Bad("surplus layer handles"));
    }
    Ok(DwgNativeLayer {
        handle,
        name,
        layer_control,
        flags,
        color_index,
        color_value,
    })
}

impl DwgUnits {
    fn metres(self, x: f64) -> R<f64> {
        // SI defines the inch as 127/5000 m and the foot as 381/1250 m.
        // Using the exact integer ratios makes e.g. 12 in == 1 ft before
        // checking reversible binary64 admission; do not silently assume mm.
        let (num, den) = match self {
            Self::Metres => (1., 1.),
            Self::Millimetres => (1., 1000.),
            Self::Inches => (127., 5000.),
            Self::Feet => (381., 1250.),
        };
        let m = (x * num) / den;
        let recovered = (m * den) / num;
        if !m.is_finite() || recovered != x {
            Err(Uns("source coordinate lost in unit conversion"))
        } else {
            Ok(m)
        }
    }
    fn point(self, p: [f64; 3]) -> R<Vec3> {
        Ok(Vec3::new(
            self.metres(p[0])?,
            self.metres(p[1])?,
            self.metres(p[2])?,
        ))
    }
}

// Persistent data, so avoid target libc atan/hypot variation. The reduced
// argument is at most tan(pi/16); atan's next term (degree 29) is < 1e-21.
fn bulge_sweep(b: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    if b == 1. {
        return PI;
    }
    let mut x = if b > 1. { 1. / b } else { b };
    for _ in 0..2 {
        x /= 1. + (1. + x * x).sqrt();
    }
    let xx = x * x;
    let mut odd = 0.;
    for k in (1..=13).rev() {
        odd = 1. / (2 * k + 1) as f64 - xx * odd;
    }
    let angle = 16. * x * (1. - xx * odd);
    if b > 1. {
        TAU - angle
    } else {
        angle
    }
}
fn norm2(x: f64, y: f64) -> f64 {
    let a = x.abs().max(y.abs());
    let b = x.abs().min(y.abs());
    if a == 0. {
        0.
    } else {
        let t = b / a;
        a * (1. + t * t).sqrt()
    }
}
fn segment(a: Vec3, b: Vec3, bulge: f64) -> R<Curve3D> {
    if a == b {
        return Err(Bad("coincident span endpoints"));
    }
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let dz = b.z - a.z;
    if !dx.is_finite() || !dy.is_finite() || !dz.is_finite() {
        return Err(Uns("span exceeds coordinate range"));
    }
    let chord = norm2(dx, dy);
    if !chord.is_finite() || !norm2(chord, dz).is_finite() {
        return Err(Uns("span length exceeds coordinate range"));
    }
    if bulge == 0. {
        return Ok(Curve3D::Line { start: a, end: b });
    }
    let h = (1. / bulge - bulge) * 0.25;
    let cx = a.x + dx * 0.5 - dy * h;
    let cy = a.y + dy * 0.5 + dx * h;
    let radius = chord * ((1. / bulge.abs() + bulge.abs()) * 0.25);
    if !chord.is_finite()
        || !radius.is_finite()
        || radius <= 0.
        || !cx.is_finite()
        || !cy.is_finite()
    {
        return Err(Uns("bulge arc exceeds coordinate range"));
    }
    let xx = (a.x - cx) / radius;
    let xy = (a.y - cy) / radius;
    let sign = bulge.signum();
    let sweep = bulge_sweep(bulge.abs());
    let tau = std::f64::consts::TAU;
    if !(0.0..tau).contains(&sweep)
        || sweep == 0.
        || (norm2(xx, xy) - 1.).abs() > 32. * f64::EPSILON
    {
        return Err(Uns("bulge arc not representable"));
    }
    let frame = Plane {
        origin: Vec3::new(cx, cy, a.z),
        x_axis: Vec3::new(xx, xy, 0.),
        y_axis: Vec3::new(-xy * sign, xx * sign, 0.),
        normal: Vec3::new(0., 0., sign),
    };
    // Validate against chord scale, not absolute survey coordinates. If a far
    // centre eats significant endpoint bits we keep the exact raw bulge but
    // refuse canonical admission rather than creating a displaced arc.
    // Double-angle identities, evaluated with the smaller ratio first.
    let t = bulge.abs().min(1. / bulge.abs());
    let sin_half = 2. * t / (1. + t * t);
    let cos_half = (1. - t * t) / (1. + t * t) * if bulge.abs() > 1. { -1. } else { 1. };
    let (sin, cos) = (
        2. * sin_half * cos_half,
        cos_half * cos_half - sin_half * sin_half,
    );
    let back = frame.origin + frame.x_axis * (radius * cos) + frame.y_axis * (radius * sin);
    if !back.x.is_finite()
        || !back.y.is_finite()
        || norm2(back.x - b.x, back.y - b.y) > 64. * f64::EPSILON * chord
    {
        return Err(Uns("bulge arc endpoint lost at model scale"));
    }
    Ok(Curve3D::Arc {
        frame,
        radius,
        angles: ParameterRange {
            min: 0.,
            max: sweep,
        },
    })
}

fn circle_support(units: DwgUnits, center: [f64; 3], radius: f64) -> R<(Plane, f64)> {
    let origin = units.point(center)?;
    let radius = units.metres(radius)?;
    for c in [origin.x, origin.y] {
        let hi = c + radius;
        let lo = c - radius;
        if !hi.is_finite() || !lo.is_finite() || hi <= c || lo >= c {
            return Err(Uns(
                "circle extrema collapse or overflow at drawing coordinates",
            ));
        }
    }
    Ok((
        Plane {
            origin,
            ..Plane::xy()
        },
        radius,
    ))
}
fn exact(source: DwgCurveEntity, units: DwgUnits) -> R<DwgExactEntity> {
    let mut curves = Vec::new();
    match &source.curve {
        DwgAnalyticCurve::Ellipse(raw) => curves.push(ellipse::exact(raw, units)?),
        DwgAnalyticCurve::Spline(raw) => curves.push(spline::exact(raw, units)?),
        DwgAnalyticCurve::Line { start, end } => {
            curves.push(segment(units.point(*start)?, units.point(*end)?, 0.)?)
        }
        DwgAnalyticCurve::Circle { center, radius } => {
            let (frame, radius) = circle_support(units, *center, *radius)?;
            curves.push(Curve3D::Circle { frame, radius })
        }
        DwgAnalyticCurve::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => {
            let max = if end_angle < start_angle {
                *end_angle + std::f64::consts::TAU
            } else {
                *end_angle
            };
            if max <= *start_angle
                || max - *start_angle >= std::f64::consts::TAU
                || (end_angle < start_angle && max - std::f64::consts::TAU != *end_angle)
            {
                return Err(Uns("wrapped native trim lost precision"));
            }
            let (frame, radius) = circle_support(units, *center, *radius)?;
            curves.push(Curve3D::Arc {
                frame,
                radius,
                angles: ParameterRange {
                    min: *start_angle,
                    max,
                },
            })
        }
        DwgAnalyticCurve::LwPolyline(p) => {
            let n = p.vertices.len();
            for i in 0..if p.closed { n } else { n - 1 } {
                let pt = |k: usize| units.point([p.vertices[k][0], p.vertices[k][1], p.elevation]);
                curves.push(segment(
                    pt(i)?,
                    pt((i + 1) % n)?,
                    p.bulges.get(i).copied().unwrap_or(0.),
                )?);
            }
        }
    }
    Ok(DwgExactEntity { source, curves })
}

/// Strict atomic selection from already-plain, CRC-bearing AcDb object records.
/// Provide all referenced LAYER records, in any order. The slice is not an
/// entire DWG. Paper-space, nested blocks, unsupported types or bad late
/// records fail the selection: no partial entity is returned. The caller must
/// supply a single source drawing: handles are not unique across drawings.
pub fn read_plain_dwg_records(
    version: DwgVersion,
    units: DwgUnits,
    records: &[PlainDwgRecord<'_>],
) -> R<PlainDwgSelection> {
    Ok(decode_records(version, units, records, false)?.selected)
}

#[derive(Debug, PartialEq)]
pub struct DwgRecordExclusion {
    pub handle: u64,
    pub object_type: u16,
    pub reason: &'static str,
    /// Native handle of an explicitly excluded layer, for dependency omissions.
    pub related_layer_handle: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub struct PlainDwgRecordInventory {
    pub selected: PlainDwgSelection,
    pub excluded: Vec<DwgRecordExclusion>,
}

/// Diagnostic inventory of an explicit same-drawing record slice, not a
/// successful whole-drawing import. An excluded record attests only its
/// header, CRC and object identity; its payload was not imported. Bad
/// checksums, invalid supported geometry, unresolved layers and limits
/// still fail this operation atomically. An explicitly indexed but
/// unsupported LAYER is inventoried, along with otherwise supported entities
/// that reference it; those entities are never left with dangling layers.
pub fn inspect_plain_dwg_records(
    version: DwgVersion,
    units: DwgUnits,
    records: &[PlainDwgRecord<'_>],
) -> R<PlainDwgRecordInventory> {
    decode_records(version, units, records, true)
}

fn decode_records(
    version: DwgVersion,
    units: DwgUnits,
    records: &[PlainDwgRecord<'_>],
    inventory: bool,
) -> R<PlainDwgRecordInventory> {
    let mut excluded = Vec::new();
    if records.len() > MAX_LOGICAL_RECORDS {
        return Err(DwgNativeError::ResourceLimit);
    }
    let mut total_bytes = 0;
    let mut vertices = MAX_LOGICAL_ARRAY_VALUES;
    let mut handles = BTreeSet::new();
    let mut layers = BTreeMap::new();
    let mut excluded_layers = BTreeSet::new();
    let mut validated_entities = Vec::new();
    for (ordinal, rec) in records.iter().enumerate() {
        if raw_container_signature(rec.bytes) {
            return Err(DwgNativeError::WholeFileNotSupported);
        }
        total_bytes = usize::checked_add(total_bytes, rec.bytes.len())
            .ok_or(DwgNativeError::ResourceLimit)?;
        if total_bytes > MAX_LOGICAL_OBJECT_BYTES {
            return Err(DwgNativeError::ResourceLimit);
        }
        if rec.handle == 0 || !handles.insert(rec.handle) {
            return Err(Bad("duplicate or null persistent handle"));
        }
        let (end, mut body, total) = object_record(rec.bytes, 0)?;
        if end != rec.bytes.len() {
            return Err(Bad("extra bytes after plain DWG object"));
        }
        let kind = body.ot()?;
        // All native R2010+ object records start with an absolute object
        // handle after the type. Do not inventory unchecked object-map IDs.
        let handle_start = body.i;
        if body.handle()? != (0, rec.handle) {
            return Err(Bad("plain object handle mismatch"));
        }
        body.i = handle_start;
        let candidate = match kind {
            51 => layer(version, rec.handle, &mut body, total).map(|layer| {
                layers.insert(rec.handle, layer);
                None
            }),
            17 | 18 | 19 | 0x23 | 0x24 | 0x4d => {
                entity(version, kind, rec.handle, total, &mut body, &mut vertices)
                    .and_then(|raw| exact(raw, units))
                    .map(Some)
            }
            // Identity-only exclusions. Do not claim that any annotation/HATCH
            // payload was decoded, or synthesize geometry from its type.
            0x01 | 0x2c => Err(Uns("native TEXT/MTEXT content and styles not decoded")),
            0x14..=0x1a => Err(Uns("native dimension geometry and style not decoded")),
            0x2d => Err(Uns("native LEADER annotation and references not decoded")),
            0x4e => Err(Uns("native HATCH loops and pattern not decoded")),
            _ => Err(Uns("unsupported plain DWG object type")),
        };
        match candidate {
            Ok(Some(e)) => validated_entities.push((ordinal, kind, e)),
            Ok(None) => {}
            Err(Uns(reason)) if inventory => {
                if kind == 51 {
                    excluded_layers.insert(rec.handle);
                }
                excluded.push((
                    ordinal,
                    DwgRecordExclusion {
                        handle: rec.handle,
                        object_type: kind,
                        reason,
                        related_layer_handle: None,
                    },
                ));
            }
            Err(e) => return Err(e),
        }
    }
    let mut entities = Vec::with_capacity(validated_entities.len());
    for (ordinal, kind, entity) in validated_entities {
        let layer_handle = entity.source.layer_handle;
        if layers.contains_key(&layer_handle) {
            entities.push(entity);
        } else if excluded_layers.contains(&layer_handle) {
            excluded.push((
                ordinal,
                DwgRecordExclusion {
                    handle: entity.source.handle,
                    object_type: kind,
                    reason: "entity references an explicitly excluded layer",
                    related_layer_handle: Some(layer_handle),
                },
            ));
        } else {
            return Err(Bad("missing referenced layer record"));
        }
    }
    // Post-pass dependencies must not change record-order diagnostics.
    excluded.sort_unstable_by_key(|(ordinal, _)| *ordinal);
    Ok(PlainDwgRecordInventory {
        selected: PlainDwgSelection {
            version,
            source_units: units,
            layers,
            entities,
        },
        excluded: excluded
            .into_iter()
            .map(|(_, exclusion)| exclusion)
            .collect(),
    })
}

#[cfg(test)]
#[path = "dwg_native_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "dwg_native/e1_public_regression.rs"]
mod e1_public_regression;
