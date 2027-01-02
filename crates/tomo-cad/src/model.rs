//! Shared, serializable CAD data model for the pure-Rust DXF engine and the
//! TOMO3D scene bridge.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::dwg::DwgHeaderInfo;

#[path = "drawing_annotations.rs"]
mod drawing_annotations;
pub use drawing_annotations::{CadAnnotation, CadAnnotationData};
pub(crate) use drawing_annotations::{
    drawing_annotations, drawing_standard_fields, dxf_display_text, dxf_unicode_name,
};

/// Errors produced while importing or exporting CAD documents.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum CadError {
    #[error("invalid DXF: {0}")]
    InvalidDxf(String),
    #[error("unsupported binary DWG: {0:?}")]
    UnsupportedBinaryDwg(DwgHeaderInfo),
    #[error("I/O error: {0}")]
    Io(String),
}

/// AutoCAD `$INSUNITS` measurement system.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum CadUnits {
    #[default]
    Unitless = 0,
    Inches = 1,
    Feet = 2,
    Miles = 3,
    Millimeters = 4,
    Centimeters = 5,
    Meters = 6,
    Kilometers = 7,
    UsSurveyFeet = 21,
}

impl CadUnits {
    pub fn from_insunits(code: i32) -> Self {
        match code {
            1 => Self::Inches,
            2 => Self::Feet,
            3 => Self::Miles,
            4 => Self::Millimeters,
            5 => Self::Centimeters,
            6 => Self::Meters,
            7 => Self::Kilometers,
            21 => Self::UsSurveyFeet,
            _ => Self::Unitless,
        }
    }

    pub fn to_insunits(&self) -> i32 {
        *self as i32
    }

    /// Multiplier converting one unit of this system to meters.
    pub fn to_meters_factor(&self) -> f64 {
        match self {
            Self::Unitless => 1.0,
            Self::Inches => 0.0254,
            Self::Feet => 0.3048,
            // Historical US survey foot, exactly 1200/3937 m before f64 rounding.
            Self::UsSurveyFeet => 1200.0 / 3937.0,
            Self::Miles => 1609.344,
            Self::Millimeters => 0.001,
            Self::Centimeters => 0.01,
            Self::Meters => 1.0,
            Self::Kilometers => 1000.0,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Unitless => "Unitless",
            Self::Inches => "Inches",
            Self::Feet => "Feet",
            Self::UsSurveyFeet => "US Survey Feet",
            Self::Miles => "Miles",
            Self::Millimeters => "Millimeters",
            Self::Centimeters => "Centimeters",
            Self::Meters => "Meters",
            Self::Kilometers => "Kilometers",
        }
    }
}

/// A DXF layer table entry, including its resolved ACI/RGB color.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadLayer {
    pub name: String,
    pub aci_color: i32,
    pub rgb: [u8; 3],
    pub color_hex: String,
    pub visible: bool,
    pub frozen: bool,
    pub locked: bool,
    pub linetype: String,
    pub entity_count: usize,
}

/// A lightweight 2D vertex with an optional arc bulge.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadVertex2D {
    pub x: f64,
    pub y: f64,
    pub bulge: f64,
}

/// Optional array repetition metadata for `MINSERT` entities.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadInsertArray {
    pub columns: u32,
    pub rows: u32,
    pub column_spacing: f64,
    pub row_spacing: f64,
}

/// Source array cell identity. Ordinary single INSERTs have no cell carrier.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct CadInsertCell {
    pub row: u32,
    pub column: u32,
}

impl CadInsertArray {
    /// Coincident cells on a zero-spacing axis represent one placement.
    pub(crate) fn counts(&self) -> Option<(u32,u32)> {
        if self.rows == 0 || self.columns == 0 ||
            !self.row_spacing.is_finite() || !self.column_spacing.is_finite() { return None; }
        Some((if self.row_spacing == 0. {1} else {self.rows},
              if self.column_spacing == 0. {1} else {self.columns}))
    }
    pub(crate) fn cell_count(&self) -> Option<usize> {
        let (rows,columns)=self.counts()?;
        (rows as usize).checked_mul(columns as usize)
    }
    pub(crate) fn cell(&self,index:usize)->Option<CadInsertCell>{
        let (_,columns)=self.counts()?;
        if index>=self.cell_count()? {return None;}
        Some(CadInsertCell{row:u32::try_from(index/columns as usize).ok()?,column:u32::try_from(index%columns as usize).ok()?})
    }
    pub(crate) fn corners(&self)->Option<[CadInsertCell;4]> {
        let (rows,columns)=self.counts()?;
        Some([CadInsertCell{row:0,column:0},CadInsertCell{row:rows-1,column:0},
            CadInsertCell{row:0,column:columns-1},CadInsertCell{row:rows-1,column:columns-1}])
    }
    pub(crate) fn shifted_position(&self,position:[f64;3],cell:CadInsertCell,angle:f64)->Option<[f64;3]>{
        let offset=self.rotated_offset(cell,angle)?;
        let shifted=std::array::from_fn(|i|position[i]+offset[i]);
        // Refuse complete loss of a nonzero cell displacement at extreme
        // authored coordinates. Do not report duplicate fabricated cells.
        (shifted.iter().all(|v|v.is_finite())&&(offset==[0.;3]||shifted!=position)).then_some(shifted)
    }
    /// Check actual mapped per-cell origins only when the grid's minimum
    /// linear separation is near the floating-coordinate rounding scale.
    /// This keeps the usual grid cheap while catching large parent offsets,
    /// unit conversion and other composed-placement precision risks.
    pub(crate) fn unique_mapped_positions(
        &self,column_step:[f64;3],row_step:[f64;3],
        mut at:impl FnMut(CadInsertCell)->Option<[f64;3]>,
    )->bool {
        let Some(count)=self.cell_count()else{return false;};
        if count<=1{return true;}
        let Some((rows,columns))=self.counts()else{return false;};
        let Some(corners)=self.corners()else{return false;};
        let mut max=0f64;
        for cell in corners {
            let Some(p)=at(cell)else{return false;};
            if p.iter().any(|v|!v.is_finite()){return false;}
            max=max.max(p[0].abs()).max(p[1].abs()).max(p[2].abs());
        }
        let norm=|v:[f64;3]|v[0].hypot(v[1]).hypot(v[2]);
        let separation=if rows>1&&columns>1 {
            // For two lattice axes, area/Frobenius is a lower singular-value
            // bound. Normalize first to avoid unnecessary overflow/underflow.
            let scale=column_step.iter().chain(row_step.iter()).map(|n|n.abs()).fold(0.,f64::max);
            if scale>0.&&scale.is_finite(){
                let a=column_step.map(|n|n/scale);let b=row_step.map(|n|n/scale);
                let cross=[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
                scale*(norm(cross)/norm(a).hypot(norm(b)))
            }else{0.}
        }else if rows>1{norm(row_step)}else{norm(column_step)};
        // No allocation for ordinary well-separated grids. The conservative
        // margin accounts for composed placement roundoff.
        if separation.is_finite()&&separation>32.*f64::EPSILON*max {return true;}
        let mut seen=std::collections::HashSet::new();
        for i in 0..count{
            let Some(cell)=self.cell(i)else{return false;};
            let Some(p)=at(cell)else{return false;};
            if p.iter().any(|v|!v.is_finite()){return false;}
            let key=p.map(|n|if n==0.{0}else{n.to_bits()});
            if seen.try_reserve(1).is_err()||!seen.insert(key){return false;}
        }
        true
    }
    pub(crate) fn unique_positions(&self,position:[f64;3],angle:f64)->bool {
        let Some((rows,columns))=self.counts()else{return false;};
        let col=if columns>1{let Some(v)=self.rotated_offset(CadInsertCell{row:0,column:1},angle)else{return false;};v}else{[0.;3]};
        let row=if rows>1{let Some(v)=self.rotated_offset(CadInsertCell{row:1,column:0},angle)else{return false;};v}else{[0.;3]};
        self.unique_mapped_positions(col,row,|cell|self.shifted_position(position,cell,angle))
    }
    /// Array spacing is in the INSERT OCS before rotation and independent of
    /// the referenced block's scale, including negative/reflected scales.
    pub(crate) fn rotated_offset(&self,cell:CadInsertCell,degrees:f64)->Option<[f64;3]>{
        let x=f64::from(cell.column)*self.column_spacing;
        let y=f64::from(cell.row)*self.row_spacing;
        let (s,c)=match degrees.rem_euclid(360.) {
            0.=>(0.,1.),90.=>(1.,0.),180.=>(0.,-1.),270.=>(-1.,0.),
            a=>a.to_radians().sin_cos(),
        };
        let result=[x*c-y*s,x*s+y*c,0.];
        result.iter().all(|v|v.is_finite()).then_some(result)
    }
}
/// A named CAD entity group (`ACAD_GROUP` dictionary / `GROUP` objects).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadGroup {
    pub name: String,
    pub entity_indices: Vec<usize>,
}

/// A single CAD drawing entity.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CadEntity {
    Line {
        layer: String,
        aci: Option<i32>,
        start: [f64; 3],
        end: [f64; 3],
    },
    Polyline {
        layer: String,
        aci: Option<i32>,
        points: Vec<[f64; 3]>,
        closed: bool,
    },
    Circle {
        layer: String,
        aci: Option<i32>,
        center: [f64; 3],
        radius: f64,
    },
    Arc {
        layer: String,
        aci: Option<i32>,
        center: [f64; 3],
        radius: f64,
        start_deg: f64,
        end_deg: f64,
    },
    Ellipse {
        layer: String,
        aci: Option<i32>,
        center: [f64; 3],
        major_axis: [f64; 3],
        minor_ratio: f64,
        start_param: f64,
        end_param: f64,
    },
    Spline {
        layer: String,
        aci: Option<i32>,
        control_points: Vec<[f64; 3]>,
        fit_points: Vec<[f64; 3]>,
        closed: bool,
        degree: u32,
    },
    Point {
        layer: String,
        aci: Option<i32>,
        position: [f64; 3],
    },
    Text {
        layer: String,
        aci: Option<i32>,
        position: [f64; 3],
        text: String,
        height: f64,
        rotation_deg: f64,
    },
    Face3D {
        layer: String,
        aci: Option<i32>,
        vertices: [[f64; 3]; 4],
        is_triangle: bool,
    },
    Insert {
        layer: String,
        aci: Option<i32>,
        block_name: String,
        insertion: [f64; 3],
        scale: [f64; 3],
        rotation_deg: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        insert_array: Option<CadInsertArray>,
    },
    Hatch {
        layer: String,
        aci: Option<i32>,
        pattern_name: String,
        solid: bool,
        loops: Vec<Vec<[f64; 3]>>,
    },
}

impl CadEntity {
    pub fn layer(&self) -> &str {
        match self {
            Self::Line { layer, .. }
            | Self::Polyline { layer, .. }
            | Self::Circle { layer, .. }
            | Self::Arc { layer, .. }
            | Self::Ellipse { layer, .. }
            | Self::Spline { layer, .. }
            | Self::Point { layer, .. }
            | Self::Text { layer, .. }
            | Self::Face3D { layer, .. }
            | Self::Insert { layer, .. }
            | Self::Hatch { layer, .. } => layer,
        }
    }

    pub fn aci(&self) -> Option<i32> {
        match self {
            Self::Line { aci, .. }
            | Self::Polyline { aci, .. }
            | Self::Circle { aci, .. }
            | Self::Arc { aci, .. }
            | Self::Ellipse { aci, .. }
            | Self::Spline { aci, .. }
            | Self::Point { aci, .. }
            | Self::Text { aci, .. }
            | Self::Face3D { aci, .. }
            | Self::Insert { aci, .. }
            | Self::Hatch { aci, .. } => *aci,
        }
    }
}

/// A reusable block definition (INSERT references these by name).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadBlock {
    pub name: String,
    /// Original BLOCK group 70 bits; external references must never be expanded as local shapes.
    #[serde(default)]
    pub flags: u16,
    /// External reference path (group 1), retained as metadata and never opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xref_path: Option<String>,
    pub base_point: [f64; 3],
    pub entities: Vec<CadEntity>,
}

/// Axis-aligned bounding box of the imported geometry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CadBounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub valid: bool,
}

impl CadBounds {
    pub fn expand(&mut self, p: [f64; 3]) {
        if !self.valid {
            self.min = p;
            self.max = p;
            self.valid = true;
            return;
        }
        for axis in 0..3 {
            self.min[axis] = self.min[axis].min(p[axis]);
            self.max[axis] = self.max[axis].max(p[axis]);
        }
    }

    pub fn center(&self) -> [f64; 3] {
        if !self.valid {
            return [0.0, 0.0, 0.0];
        }
        std::array::from_fn(|axis| (self.min[axis] + self.max[axis]) * 0.5)
    }

    /// True when the drawing center is far from the origin (survey / GIS data).
    pub fn is_georeferenced(&self) -> bool {
        let [cx, cy, _] = self.center();
        cx.abs() > 10_000.0 || cy.abs() > 10_000.0
    }
}

/// A fully parsed CAD drawing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadDocument {
    pub acad_version: String,
    pub units: CadUnits,
    pub layers: Vec<CadLayer>,
    pub blocks: HashMap<String, CadBlock>,
    pub entities: Vec<CadEntity>,
    pub bounds: CadBounds,
    pub warnings: Vec<String>,
    /// Source annotations in block-definition or model/paper-space coordinates.
    /// A dimension or leader is metadata, not certified dimension geometry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<CadAnnotation>,
    /// Named groups of top-level model-space entities (by index into `entities`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<CadGroup>,
    /// Source DWG codepage ID (31 = GB2312, 39 = ANSI-936) when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codepage: Option<u16>,
    /// `$DIMLFAC` linear dimension scale factor when declared in header.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dim_scale_factor: Option<f64>,
    /// `$DIMPOST` dimension suffix/prefix when declared in header (e.g. `"m"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dim_post: Option<String>,
    /// `$MEASUREMENT` system flag (`0` = imperial, `1` = metric) when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measurement: Option<u16>,
}

/// Options controlling DXF import.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadImportOptions {
    pub unit_scale_override: Option<f64>,
    pub center_to_origin: bool,
    pub include_layers: Option<Vec<String>>,
    pub curve_segments: usize,
}

impl Default for CadImportOptions {
    fn default() -> Self {
        Self {
            unit_scale_override: None,
            center_to_origin: false,
            include_layers: None,
            curve_segments: 32,
        }
    }
}

/// Options controlling DXF export.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadExportOptions {
    pub units: CadUnits,
    pub unit_scale: f64,
    pub acad_version: String,
    pub origin_offset: [f64; 3],
}

impl Default for CadExportOptions {
    fn default() -> Self {
        Self {
            units: CadUnits::Meters,
            unit_scale: 1.0,
            acad_version: "AC1015".into(),
            origin_offset: [0.0, 0.0, 0.0],
        }
    }
}

// --- TOMO3D frontend scene-bridge payload ---------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadSceneCurve {
    pub id: String,
    pub name: String,
    pub layer: String,
    pub color: [u8; 3],
    pub points: Vec<[f64; 3]>,
    pub closed: bool,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadSceneMesh {
    pub id: String,
    pub name: String,
    pub layer: String,
    pub color: [u8; 3],
    pub vertices: Vec<[f64; 3]>,
    pub faces: Vec<[usize; 3]>,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadSceneText {
    pub id: String,
    pub name: String,
    pub layer: String,
    pub color: [u8; 3],
    pub position: [f64; 3],
    pub text: String,
    pub height: f64,
    pub rotation_deg: f64,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadSceneLayer {
    pub name: String,
    pub color: [u8; 3],
    pub visible: bool,
    pub frozen: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct CadStats {
    pub entity_count: usize,
    pub layer_count: usize,
    pub block_count: usize,
    pub curve_count: usize,
    pub mesh_count: usize,
    pub text_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadScenePayload {
    pub layers: Vec<CadSceneLayer>,
    pub curves: Vec<CadSceneCurve>,
    pub meshes: Vec<CadSceneMesh>,
    pub texts: Vec<CadSceneText>,
    pub origin_offset: [f64; 3],
    pub stats: CadStats,
}
