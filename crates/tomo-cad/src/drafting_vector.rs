//! Engineering drawing exchange for the ordered, classified strokes from
//! the native workbench projector. This is a vector sheet, not a certified
//! round trip of a 3D B-Rep or an analytic curve. No model is read or changed.
use super::{text_budget, Dxf, ExactDrawingError, Number};
use crate::CadUnits;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use tomo_nurbs::brep::v2::workbench_drafting::{DrawingLayer, DrawingStroke, DrawingView};

type P = [f64; 2];
type Result<T> = std::result::Result<T, ExactDrawingError>;
const LAYERS: [(DrawingLayer, &str, i32, &str, i32); 3] = [
    (DrawingLayer::Visible, "Make2D_Visible", 7, "CONTINUOUS", 25),
    (DrawingLayer::Hidden, "Make2D_Hidden", 8, "MAKE2D_DASH", 18),
    (DrawingLayer::Section, "Make2D_Section", 7, "CONTINUOUS", 50),
];
// Plot the thin hidden stroke below solid visible strokes and the thick cut outline.
const PAINT_ORDER: [usize; 3] = [1, 0, 2];
fn finite(x: f64) -> Result<f64> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(ExactDrawingError::Precision(
            "drawing contains a non-finite coordinate or span",
        ))
    }
}
fn role_name(role: DrawingLayer) -> &'static str {
    match role {
        DrawingLayer::Visible => LAYERS[0].1,
        DrawingLayer::Hidden => LAYERS[1].1,
        DrawingLayer::Section => LAYERS[2].1,
    }
}
#[derive(Clone, Copy)]
struct Bounds {
    lo: P,
    hi: P,
}
impl Bounds {
    fn point(p: P) -> Self {
        Self { lo: p, hi: p }
    }
    fn extend(&mut self, p: P) {
        for (i, x) in p.into_iter().enumerate() {
            self.lo[i] = self.lo[i].min(x);
            self.hi[i] = self.hi[i].max(x);
        }
    }
    fn span(self, axis: usize) -> f64 {
        self.hi[axis] - self.lo[axis]
    }
}
fn moved(p: P, d: P) -> Result<P> {
    Ok([finite(p[0] + d[0])?, finite(p[1] + d[1])?])
}

struct Sheet<'a> {
    views: Vec<(&'a DrawingView, P)>,
    bounds: Bounds,
}
impl<'a> Sheet<'a> {
    fn layout(views: &'a [DrawingView], scale: f64) -> Result<Self> {
        if !scale.is_finite() || scale <= 0. {
            return Err(ExactDrawingError::InvalidProof(
                "enter a positive drawing scale, for example 1:100",
            ));
        }
        let mut sections = Vec::new();
        let mut has_ink = false;
        for view in views {
            let mut b: Option<Bounds> = None;
            for stroke in &view.strokes {
                if stroke.points.len() < 2 {
                    return Err(ExactDrawingError::InvalidProof(
                        "drawing stroke has fewer than two coordinates",
                    ));
                }
                for &p in &stroke.points {
                    finite(p[0])?;
                    finite(p[1])?;
                    b.get_or_insert_with(|| Bounds::point(p)).extend(p);
                }
            }
            // Preserve the cell for an end-on (empty) projection in a four-view sheet.
            has_ink |= b.is_some();
            sections.push((view, b.unwrap_or_else(|| Bounds::point([0., 0.]))));
        }
        if !has_ink {
            return Err(ExactDrawingError::InvalidProof(
                "there are no projected strokes to export",
            ));
        }
        // One view retains its actual drawing coordinates. Multiple views
        // are tiled by translation only, with a 10 mm paper gutter.
        let mut placed = Vec::with_capacity(sections.len());
        let mut overall: Option<Bounds> = None;
        let mut row_top = 0.;
        let x_step = sections
            .iter()
            .step_by(2)
            .map(|e| e.1.span(0))
            .fold(0., f64::max)
            + 0.01 * scale;
        let multi = sections.len() > 1;
        for row in sections.chunks(2) {
            for (col, &(v, b)) in row.iter().enumerate() {
                let offset = if multi {
                    [col as f64 * x_step - b.lo[0], row_top - b.hi[1]]
                } else {
                    [0., 0.]
                };
                let lo = moved(b.lo, offset)?;
                let hi = moved(b.hi, offset)?;
                let all = overall.get_or_insert_with(|| Bounds::point(lo));
                all.extend(lo);
                all.extend(hi);
                placed.push((v, offset));
            }
            row_top -= row.iter().map(|v| v.1.span(1)).fold(0., f64::max) + 0.01 * scale;
        }
        Ok(Self {
            views: placed,
            bounds: overall.ok_or(ExactDrawingError::Precision("drawing layout contains no views"))?,
        })
    }
}
fn xml_attr(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => {
                let _ = write!(out, "&#{};", ch as u32);
            }
            '\u{0}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            _ => out.push(ch),
        }
    }
    out
}
type LayerMap = BTreeMap<String, String>;
fn svg_stroke(out: &mut String, view: &str, d: P, stroke: &DrawingStroke) -> Result<()> {
    let mut p = stroke.points.iter().map(|&p| moved(p, d));
    if stroke.points.len() == 2 {
        let (Some(a), Some(b)) = (p.next(), p.next()) else {
            return Err(ExactDrawingError::Precision("two-point stroke missing endpoints"));
        };
        let a = a?;
        let b = b?;
        let _ = write!(
            out,
            r#"<line x1="{}" y1="{}" x2="{}" y2="{}""#,
            Number(a[0]),
            Number(-a[1]),
            Number(b[0]),
            Number(-b[1])
        );
    } else {
        out.push_str("<polyline points=\"");
        for point in p {
            let [x, y] = point?;
            let _ = write!(out, "{},{} ", Number(x), Number(-y));
        }
        out.push('"');
    }
    write!(
        out,
        r#" data-view="{}" data-source="{}""#,
        view,
        xml_attr(&stroke.source)
    )
    .unwrap();
    if let Some(edge) = &stroke.edge {
        write!(out, r#" data-edge="{}""#, xml_attr(edge)).unwrap();
    }
    out.push_str("/>\n");
    text_budget(out)
}
/// SVG physical dimensions are paper mm at 1:scale, independent of project units.
pub fn drawing_svg(views: &[DrawingView], scale: f64) -> Result<String> {
    drawing_svg_with_layers(views, scale, &BTreeMap::new())
}
pub fn drawing_svg_with_layers(
    views: &[DrawingView],
    scale: f64,
    source_layers: &LayerMap,
) -> Result<String> {
    let sheet = Sheet::layout(views, scale)?;
    let b = sheet.bounds;
    // Give horizontal and vertical drawings a finite page and do not crop boundary ink.
    let pad = finite(0.002 * scale)?;
    let w = finite(b.span(0) + 2. * pad)?;
    let h = finite(b.span(1) + 2. * pad)?;
    let mut out = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" width="{}mm" height="{}mm" viewBox="{} {} {} {}" data-scale-denominator="{}" fill="none" stroke="black" stroke-linejoin="round">
"#,
        Number(finite(w / scale * 1000.)?),
        Number(finite(h / scale * 1000.)?),
        Number(finite(b.lo[0] - pad)?),
        Number(finite(-b.hi[1] - pad)?),
        Number(w),
        Number(h),
        Number(scale)
    );
    for index in PAINT_ORDER {
        let (role, name, _, _, weight) = LAYERS[index];
        let pen = Number(scale * (f64::from(weight) * 0.00001));
        write!(
            out,
            r#"<g id="{name}" inkscape:groupmode="layer" inkscape:label="{name}" stroke-width="{pen}""#
        ).unwrap();
        if role == DrawingLayer::Hidden {
            write!(
                out,
                r#" stroke-dasharray="{} {}""#,
                Number(scale * 0.004),
                Number(scale * 0.002)
            )
            .unwrap();
        }
        out.push_str(">\n");
        let mut parts: BTreeMap<&str, Vec<(&str, P, &DrawingStroke)>> = BTreeMap::new();
        for (v, d) in &sheet.views {
            for stroke in &v.strokes {
                if stroke.layer == role {
                    parts
                        .entry(
                            source_layers
                                .get(&stroke.source)
                                .map(String::as_str)
                                .unwrap_or(""),
                        )
                        .or_default()
                        .push((&v.name, *d, stroke));
                }
            }
        }
        for (idx, (source, strokes)) in parts.into_iter().enumerate() {
            if !source.is_empty() {
                writeln!(
                    out,
                    r#"<g id="{name}-{idx}" inkscape:groupmode="layer" inkscape:label="{}">"#,
                    xml_attr(source)
                )
                .unwrap();
            }
            for (view, d, stroke) in strokes {
                svg_stroke(&mut out, &xml_attr(view), d, stroke)?;
            }
            if !source.is_empty() {
                out.push_str("</g>\n");
            }
        }
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    text_budget(&out)?;
    Ok(out)
}
// DXF layer tables are flat, case-insensitive, and do not allow some characters.
// Keep the class prefix on each source sublayer and resolve collisions deterministically.
fn layer_symbol(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_control() || "<>/\\\":;?*|=,`~".contains(c) {
            write!(out, "~{:X}~", u32::from(c)).unwrap();
        } else {
            out.push(c);
        }
    }
    out
}
type Symbols = BTreeMap<(usize, String), String>;
fn symbols(sheet: &Sheet<'_>, sources: &LayerMap) -> Symbols {
    if sources.is_empty() {
        return BTreeMap::new();
    }
    let mut pairs = BTreeSet::new();
    for (v, _) in &sheet.views {
        for s in &v.strokes {
            if let Some(name) = sources.get(&s.source).filter(|n| !n.is_empty()) {
                let i = LAYERS.iter().position(|r| r.0 == s.layer).unwrap();
                pairs.insert((i, name.clone()));
            }
        }
    }
    let mut used = BTreeSet::new();
    let mut map = BTreeMap::new();
    for (i, name) in pairs {
        let stem = format!("{}__{}", LAYERS[i].1, layer_symbol(&name));
        let mut seq = 0;
        let symbol = loop {
            let suffix = if seq == 0 {
                String::new()
            } else {
                format!("~{seq}")
            };
            // Reserve room in the symbol name even for multibyte characters.
            let mut len = stem.len().min(250 - suffix.len());
            while !stem.is_char_boundary(len) {
                len -= 1;
            }
            let name = format!("{}{}", &stem[..len], suffix);
            if used.insert(name.to_lowercase()) {
                break name;
            }
            seq += 1;
        };
        map.insert((i, name), symbol);
    }
    map
}
fn dxf_xy(w: &mut Dxf, tag: u16, p: P, d: P, factor: f64) -> Result<()> {
    let [x, y] = moved(p, d)?;
    w.real(tag, finite(x * factor)?)?;
    w.real(tag + 10, finite(y * factor)?)?;
    Ok(())
}
/// DXF entities stay at full model size in the chosen units. The scale only sets
/// sheet gutters and the plotting dash scale, never the length of a model edge.
pub fn drawing_dxf(views: &[DrawingView], units: CadUnits, scale: f64) -> Result<String> {
    drawing_dxf_with_layers(views, units, scale, &BTreeMap::new())
}
pub fn drawing_dxf_with_layers(
    views: &[DrawingView],
    units: CadUnits,
    scale: f64,
    sources: &LayerMap,
) -> Result<String> {
    let sheet = Sheet::layout(views, scale)?;
    let factor = 1. / units.to_meters_factor();
    let extra = symbols(&sheet, sources);
    let mut w = Dxf::new();
    w.section("HEADER")?;
    for (name, code, value) in [("$ACADVER", 1, "AC1021"), ("$HANDSEED", 5, "100000")] {
        w.pair(9, name)?;
        w.pair(code, value)?;
    }
    w.pair(9, "$INSUNITS")?;
    w.pair(70, units.to_insunits())?;
    w.pair(9, "$LTSCALE")?;
    w.real(40, finite(scale * factor)?)?;
    for (key, p) in [("$EXTMIN", sheet.bounds.lo), ("$EXTMAX", sheet.bounds.hi)] {
        w.pair(9, key)?;
        dxf_xy(&mut w, 10, p, [0., 0.], factor)?;
        w.pair(30, 0)?;
    }
    w.pair(0, "ENDSEC")?;
    let mut rows = vec![("0", 7, "CONTINUOUS", -3)];
    rows.extend(LAYERS.iter().map(|&(_, n, c, t, g)| (n, c, t, g)));
    rows.extend(extra.iter().map(|((i, _), n)| {
        let (_, _, c, t, g) = LAYERS[*i];
        (n.as_str(), c, t, g)
    }));
    let records = w.drawing_symbol_tables(1., &rows, true)?;
    w.standard_blocks(&records)?;
    w.section("ENTITIES")?;
    for i in PAINT_ORDER {
        for (v, d) in &sheet.views {
            for stroke in v.strokes.iter().filter(|s| s.layer == LAYERS[i].0) {
                let layer = sources
                    .get(&stroke.source)
                    .and_then(|n| extra.get(&(i, n.clone())))
                    .map(String::as_str)
                    .unwrap_or_else(|| role_name(stroke.layer));
                let points = &stroke.points;
                if points.len() == 2 {
                    w.entity("LINE", &records[0], layer)?;
                    w.pair(100, "AcDbLine")?;
                    for (tag, &p) in [10, 11].into_iter().zip(points) {
                        dxf_xy(&mut w, tag, p, *d, factor)?;
                        w.pair(tag + 20, 0)?;
                    }
                } else {
                    let closed = points.first() == points.last();
                    let n = points.len() - usize::from(closed);
                    w.entity("LWPOLYLINE", &records[0], layer)?;
                    w.pair(100, "AcDbPolyline")?;
                    w.pair(90, n)?;
                    w.pair(70, i32::from(closed))?;
                    for &p in &points[..n] {
                        dxf_xy(&mut w, 10, p, *d, factor)?;
                    }
                }
            }
        }
    }
    w.pair(0, "ENDSEC")?;
    w.pair(0, "EOF")?;
    Ok(w.out)
}

/// PDF numbers cannot use exponent notation. Keep sub-micron page precision
/// while retaining exact physical scale rather than fitting to a paper size.
fn pdf_number(v:f64)->Result<String>{
    finite(v)?;
    let s=format!("{v:.9}");
    let s=s.trim_end_matches('0').trim_end_matches('.');
    Ok(if s=="-0"{"0"}else{s}.to_owned())
}
fn pdf_label(s:&str)->String{
    let mut out=String::from("<FEFF");
    for u in s.encode_utf16(){write!(out,"{u:04X}").unwrap();}
    out.push('>');out
}

/// Vector PDF of the same native classified drawing used by SVG and DXF.
/// PDF points are paper points (72/inch), with a 2mm margin and true scale.
/// Optional-content groups preserve visible, hidden, section and source roles.
pub fn drawing_pdf_with_layers(views:&[DrawingView],scale:f64,source_layers:&LayerMap)->Result<String>{
    let sheet=Sheet::layout(views,scale)?;
    let b=sheet.bounds;
    let pt=72./0.0254/scale;
    let pad=finite(0.002*scale)?;
    let w=pdf_number((b.span(0)+2.*pad)*pt)?;
    let h=pdf_number((b.span(1)+2.*pad)*pt)?;
    let mut labels:Vec<String>=LAYERS.iter().map(|row|row.1.into()).collect();
    let names:BTreeSet<&str>=sheet.views.iter().flat_map(|(v,_)|&v.strokes)
        .filter_map(|s|source_layers.get(&s.source).map(String::as_str)).collect();
    let source_idx:BTreeMap<&str,usize>=names.into_iter().map(|name|{
        let idx=labels.len();labels.push(format!("Source: {name}"));(name,idx)
    }).collect();
    let mut content=String::from("1 J 1 j 0 G\n");
    for index in PAINT_ORDER{
        let (role,_,_,_,weight)=LAYERS[index];
        writeln!(content,"/OC /L{index} BDC").unwrap();
        writeln!(content,"{} w",pdf_number(f64::from(weight)*0.01*72./25.4)?).unwrap();
        if role==DrawingLayer::Hidden{
            writeln!(content,"[{} {}] 0 d 0.45 G",pdf_number(4.*72./25.4)?,pdf_number(2.*72./25.4)?).unwrap();
        }else{content.push_str("[] 0 d 0 G\n");}
        for (view,d) in &sheet.views{
            for stroke in view.strokes.iter().filter(|s|s.layer==role){
                let source=source_layers.get(&stroke.source).and_then(|s|source_idx.get(s.as_str()));
                if let Some(i)=source{writeln!(content,"/OC /L{i} BDC").unwrap();}
                for (i,&p) in stroke.points.iter().enumerate(){
                    let p=moved(p,*d)?;
                    let (x,y)=(pdf_number((p[0]-b.lo[0]+pad)*pt)?,pdf_number((p[1]-b.lo[1]+pad)*pt)?);
                    writeln!(content,"{x} {y} {}",if i==0{"m"}else{"l"}).unwrap();
                }
                content.push_str("S\n");
                if source.is_some(){content.push_str("EMC\n");}
                text_budget(&content)?;
            }
        }
        content.push_str("EMC\n");
    }
    // Objects 1-4 are the document/page and exact vector stream; 5+ are
    // named optional-content groups. All generated text is ASCII (labels
    // encoded in UTF-16BE hex), so byte offsets are deterministic.
    let refs=(0..labels.len()).map(|i|format!("{} 0 R",i+5)).collect::<Vec<_>>().join(" ");
    let properties=(0..labels.len()).map(|i|format!("/L{i} {} 0 R",i+5)).collect::<Vec<_>>().join(" ");
    let mut objects=vec![
        format!("<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [{refs}] /D << /Order [{refs}] /ON [{refs}] >> >> >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources << /Properties << {properties} >> >> /Contents 4 0 R >>"),
        format!("<< /Length {} >>\nstream\n{content}endstream",content.len()),
    ];
    objects.extend(labels.iter().map(|name|format!("<< /Type /OCG /Name {} >>",pdf_label(name))));
    let mut pdf=String::from("%PDF-1.5\n");
    let mut offsets=Vec::new();
    for (i,obj) in objects.iter().enumerate(){
        offsets.push(pdf.len());
        writeln!(pdf,"{} 0 obj\n{obj}\nendobj",i+1).unwrap();
        text_budget(&pdf)?;
    }
    let xref=pdf.len();
    writeln!(pdf,"xref\n0 {}\n0000000000 65535 f ",objects.len()+1).unwrap();
    for off in offsets{writeln!(pdf,"{off:010} 00000 n ").unwrap();}
    writeln!(pdf,"trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",objects.len()+1).unwrap();
    text_budget(&pdf)?;
    Ok(pdf)
}

#[cfg(test)]
mod pdf_tests {
    use super::*;
    #[test]
    fn pdf_keeps_native_strokes_scale_and_optional_content(){
        let views=[DrawingView{name:"top".into(),strokes:vec![
            DrawingStroke{source:"wall".into(),edge:None,layer:DrawingLayer::Visible,points:vec![[0.,0.],[6.,0.]]},
            DrawingStroke{source:"wall".into(),edge:None,layer:DrawingLayer::Hidden,points:vec![[0.,1.],[6.,1.]]},
            DrawingStroke{source:"wall".into(),edge:None,layer:DrawingLayer::Section,points:vec![[0.,0.],[0.,2.]]},
        ]}];
        let pdf=drawing_pdf_with_layers(&views,50.,&BTreeMap::from([("wall".into(),"外墙".into())])).unwrap();
        assert!(pdf.starts_with("%PDF-1.5"));
        assert!(pdf.ends_with("%%EOF\n"));
        let a=pdf_number(2.*72./25.4).unwrap();
        let b=pdf_number(122.*72./25.4).unwrap();
        assert!(pdf.contains(&format!("{a} {a} m\n{b} {a} l\nS")));
        assert!(pdf.contains("/OC /L0 BDC"));
        assert!(pdf.contains("/OC /L1 BDC"));
        assert!(pdf.contains("/OC /L2 BDC"));
        assert!(pdf.contains("/OC /L3 BDC"));
        assert!(pdf.contains(&pdf_label("Source: 外墙")));
        let xref=pdf.rsplit_once("startxref\n").unwrap().1.lines().next().unwrap().parse::<usize>().unwrap();
        assert!(pdf[xref..].starts_with("xref\n"));
    }
}
