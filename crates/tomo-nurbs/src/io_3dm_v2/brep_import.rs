    use super::*;
    use crate::brep::v2::*;
    use tomo_geom::Plane;
    pub(super) const CLASS_BREP: [u8; 16] = [
        0xc5, 0xdb, 0xb5, 0x60, 0x60, 0xe6, 0xd3, 0x11, 0xbf, 0xe4, 0, 0x10, 0x83, 1, 0x22, 0xf0,
    ];
    const LINE: [u8; 16] = [
        0xdb, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22, 0xf0,
    ];
    const ANON: u32 = 0x40008000;
    #[derive(Clone)]
    struct Line {
        nurbs: bool,
        geometry: Option<Curve3D>,
        a: Vec3,
        b: Vec3,
        domain: [f64; 2],
    }
    fn xyz(r: &mut Read<'_>) -> R<Vec3> {
        Ok(Vec3::new(r.f64()?, r.f64()?, r.f64()?))
    }
    fn dom(r: &mut Read<'_>) -> R<[f64; 2]> {
        let v = [r.f64()?, r.f64()?];
        if v[0] >= v[1] {
            return Err(bad("invalid parameter interval"));
        }
        Ok(v)
    }
    fn idx(r: &mut Read<'_>) -> R<usize> {
        let n = r.u32()? as usize;
        if n > MAX_CVS {
            return Err(bad("B-Rep index or count too large"));
        }
        Ok(n)
    }
    fn list(r: &mut Read<'_>) -> R<Vec<usize>> {
        let n = idx(r)?;
        if n > r.0.len() / 4 {
            return Err(bad("truncated topology index list"));
        }
        (0..n).map(|_| idx(r)).collect()
    }
    fn bool32(r: &mut Read<'_>) -> R<bool> {
        match r.u32()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(bad("invalid orientation flag")),
        }
    }
    fn at<T>(a: &[T], i: usize) -> R<&T> {
        a.get(i)
            .ok_or_else(|| bad("missing B-Rep topology reference"))
    }
    fn slots<T>(raw: Chunk<'_>, mut extract: impl FnMut([u8; 16], Chunk<'_>) -> R<T>) -> R<Vec<T>> {
        let mut p = Read(raw.data);
        if p.byte()? != 0x10 {
            return Err(unsupported("geometry array version"));
        }
        let n = idx(&mut p)?;
        if n > p.0.len() / 16 {
            return Err(bad("truncated geometry array"));
        }
        let mut crc_direct = raw.data[..5].to_vec();
        let mut out = Vec::new();
        for _ in 0..n {
            let b = p.take(4)?;
            crc_direct.extend_from_slice(b);
            if b != 1u32.to_le_bytes() {
                return Err(unsupported("empty geometry slot"));
            }
            let (id, d) = class(p.expect(CLASS)?)?;
            out.push(extract(id, d)?);
        }
        p.done()?;
        raw.check(&[&crc_direct])?;
        Ok(out)
    }
    fn line(id: [u8; 16], d: Chunk<'_>, dim: i32) -> R<Line> {
        line_engineering(id,d,dim,false)
    }
    fn line_engineering(id:[u8;16],d:Chunk<'_>,dim:i32,authored_engineering:bool)->R<Line>{

        if id == write_geometry::ARC_UUID {
            d.check(&[d.data])?;
            let mut r=Read(d.data);
            if r.byte()?!=0x10 {return Err(unsupported("native arc record version"));}
            let (origin,x_axis,y_axis,normal)=(xyz(&mut r)?,xyz(&mut r)?,xyz(&mut r)?,xyz(&mut r)?);
            let eq=xyz(&mut r)?; let offset=r.f64()?;
            if eq!=normal || (eq.dot(origin)+offset).abs()>128.*f64::EPSILON*(eq.dot(origin).abs()+offset.abs()).max(1.) {
                return Err(bad("native arc plane equation disagree"));
            }
            let frame=Plane{origin,x_axis,y_axis,normal};
            RigidPlacement::try_from(frame)?;
            let radius=r.f64()?;
            r.take(72)?;
            let domain=dom(&mut r)?;
            let full=(domain[1]-domain[0]-std::f64::consts::TAU).abs()<=1e-12;
            if dom(&mut r)?!=domain || r.i32()?!=dim || radius<=0. || domain[1]-domain[0]>std::f64::consts::TAU+1e-12 || (full&&dim==3&&domain!=[0.,std::f64::consts::TAU]) {
                return Err(unsupported("native arc domain is not a regular arc or full circle"));
            }
            r.done()?;
            if dim==2 && (origin.z!=0. || x_axis!=Vec3::unit_x() || !(y_axis==Vec3::unit_y() || y_axis == -Vec3::unit_y())){
                return Err(unsupported("native 2D arc requires a canonical oriented XY basis"));
            }
            let angles=ParameterRange{min:domain[0],max:domain[1]};
            return Ok(Line{nurbs:false,geometry:Some(if full&&dim==3{Curve3D::Circle{frame,radius}}else{Curve3D::Arc{frame,radius,angles}}),
                a:write_geometry::arc_point(frame,radius,domain[0]),b:write_geometry::arc_point(frame,radius,domain[1]),domain});
        }
        if id == UUID_CURVE {
            // Authored class identity is bound before decoding. Keep the
            // complete 3D NURBS master, even a two-pole line, for the native
            // tensor boundary certificate below. Ordinary external trims
            // retain the original strict classifier.
            if dim==3 && authored_engineering {
                let Native3dmGeometry::Curve(Curve3D::NurbsCurve{curve})=geom(id,d,4)? else{return Err(unsupported("native spline edge"));};
                if curve.closed{return Err(unsupported("native natural edge is not a closed curve"));}
                curve.validate()?;
                let (a,b)=curve.domain();
                return Ok(Line{nurbs:false,a:curve.evaluate(a),b:curve.evaluate(b),domain:[a,b],geometry:Some(Curve3D::NurbsCurve{curve})});
            }
            // Quadratic three-pole native ellipses used by natural rim blends.
            // Other spline trimming contracts remain unchanged.
            if dim==3 && d.data.get(9..13)==Some(3u32.to_le_bytes().as_slice()) {
                let Native3dmGeometry::Curve(Curve3D::NurbsCurve{curve})=geom(id,d,4)? else {return Err(unsupported("native quadratic edge"));};
                if curve.degree!=2 || curve.control_points.len()!=3 || curve.closed {return Err(unsupported("native curved edge needs a complete quadratic master"));}
                let (a,b)=curve.domain();
                return Ok(Line{nurbs:false,a:curve.evaluate(a),b:curve.evaluate(b),domain:[a,b],geometry:Some(Curve3D::NurbsCurve{curve})});
            }
            d.check(&[d.data])?;
            let mut r = Read(d.data);
            let ver = r.byte()?;
            if !matches!(ver, 0x10 | 0x11)
                || r.i32()? != dim
                || r.i32()? != 0
                || r.u32()? != 2
                || r.u32()? != 2
            {
                return Err(unsupported(
                    "edge or trim is not a two-pole polynomial line",
                ));
            }
            r.take(56)?;
            let k = knots(&mut r, 1, 2)?;
            if r.u32()? != 2 {
                return Err(bad("invalid linear NURBS controls"));
            }
            let point = |r: &mut Read<'_>| -> R<Vec3> {
                Ok(Vec3::new(
                    r.f64()?,
                    r.f64()?,
                    if dim == 3 { r.f64()? } else { 0. },
                ))
            };
            let a = point(&mut r)?;
            let b = point(&mut r)?;
            if a == b {
                return Err(bad("zero-length NURBS edge or trim"));
            }
            if ver == 0x11 && r.byte()? > 1 {
                return Err(bad("invalid friendly tag"));
            }
            r.done()?;
            return Ok(Line {
                a,
                b,
                nurbs: true, geometry:None,
                domain: [k[1], k[2]],
            });
        }
        if id != LINE {
            return Err(unsupported("non-line B-Rep edge/trim support"));
        }
        d.check(&[d.data])?;
        let mut p = Read(d.data);
        if p.byte()? != 0x10 {
            return Err(unsupported("line archive version"));
        }
        let a = xyz(&mut p)?;
        let b = xyz(&mut p)?;
        let domain = dom(&mut p)?;
        if p.i32()? != dim || a == b || (dim == 2 && (a.z != 0. || b.z != 0.)) {
            return Err(bad("invalid trim/edge line"));
        }
        p.done()?;
        Ok(Line {
            a,
            b,
            domain,
            nurbs: false, geometry:None,
        })
    }
    fn scaled_curve(curve:&Curve3D,scale:f64)->Curve3D{
        let mut c=curve.clone();
        match &mut c {
            Curve3D::Arc{frame,radius,..}|Curve3D::Circle{frame,radius}=>{frame.origin=frame.origin*scale;*radius*=scale;},
            Curve3D::NurbsCurve{curve}=>{for p in &mut curve.control_points {p.pos=p.pos*scale;}},
            _=>unreachable!("only actual curved master is passed here"),
        }
        c
    }
    fn planar_arc(g:&Line,scale:f64,flip:bool)->R<PCurve2D>{
        let Some(Curve3D::Arc{frame,radius,angles})=&g.geometry else{return Err(bad("missing native trim arc"));};
        let reversed=frame.y_axis == -Vec3::unit_y();
        let angles=if reversed {ParameterRange{min:-angles.max,max:-angles.min}} else {*angles};
        Ok(PCurve2D::Arc{center:[frame.origin.x*scale,frame.origin.y*scale],radius:radius*scale,angles,reversed:reversed^flip})
    }
    fn rows<T>(
        raw: Chunk<'_>,
        min_row: usize,
        versions: &[u8],
        mut take: impl FnMut(&mut Read<'_>) -> R<T>,
        tail: impl FnOnce(u8, usize, &mut Read<'_>) -> R<()>,
    ) -> R<Vec<T>> {
        raw.check(&[raw.data])?;
        let mut p = Read(raw.data);
        let ver = p.byte()?;
        if !versions.contains(&ver) {
            return Err(unsupported("topology array version"));
        }
        let n = idx(&mut p)?;
        if n > p.0.len() / min_row {
            return Err(bad("truncated topology array"));
        }
        let mut out = Vec::new();
        for i in 0..n {
            if idx(&mut p)? != i {
                return Err(bad("stored topology index mismatch"));
            }
            out.push(take(&mut p)?);
        }
        tail(ver, n, &mut p)?;
        p.done()?;
        Ok(out)
    }
    struct AffineChart {
        frame: Plane,
        p: Vec3,
        du: Vec3,
        dv: Vec3,
    }
    struct Chart {
        native: Native3dmFaceSupport,
        affine: Option<AffineChart>,
        u: [f64; 2],
        v: [f64; 2],
    }
    impl Chart {
        #[cfg(test)]
        fn extract(id: [u8; 16], d: Chunk<'_>, scale: f64) -> R<Self> {
            Self::extract_engineering(id,d,scale,false)
        }
        fn extract_engineering(id:[u8;16],d:Chunk<'_>,scale:f64,authored_engineering:bool)->R<Self>{

            const PLANE: [u8; 16] = [
                0xdf, 0xd4, 0xd7, 0x4e, 0x47, 0xe9, 0xd3, 0x11, 0xbf, 0xe5, 0, 0x10, 0x83, 1, 0x22,
                0xf0,
            ];
            if id == write_geometry::REV_UUID {
                let mut r=Read(d.data);
                if r.byte()?!=0x20{return Err(unsupported("native revolution version"))}
                let aa=xyz(&mut r)?;let zz=xyz(&mut r)?;
                let angle=dom(&mut r)?;let u=dom(&mut r)?;
                let lo=xyz(&mut r)?;let hi=xyz(&mut r)?;
                if angle!=[0.,std::f64::consts::TAU]||u!=angle||lo.x>hi.x||lo.y>hi.y||lo.z>hi.z||r.u32()?!=0||r.byte()?!=1 {
                    return Err(unsupported("native sphere requires a complete non-transposed revolution"));
                }
                let (section,data)=class(r.expect(CLASS)?)?;
                r.done()?;d.check(&[&d.data[..134]])?;
                let profile=line(section,data,3)?;
                let [v0,v1]=profile.domain;
                let Some(Curve3D::Arc{frame:meridian,radius,angles:_})=profile.geometry else{return Err(unsupported("native full sphere requires an actual meridian arc"));};
                let pole=std::f64::consts::FRAC_PI_2;
                let axis=(zz-aa).normalize();
                if v0!=-pole||v1!=pole||axis.distance(meridian.y_axis)>1e-9||((meridian.origin-aa).cross(axis)*scale).length()>1e-9 {
                    return Err(unsupported("native meridian is not a complete sphere revolution about its own axis"));
                }
                let frame=Plane{origin:meridian.origin*scale,x_axis:meridian.x_axis,y_axis:axis.cross(meridian.x_axis),normal:axis};
                RigidPlacement::try_from(frame)?;
                return Ok(Chart{native:Native3dmFaceSupport::Sphere{frame,radius:radius*scale},affine:None,u,v:[v0,v1]})
            }
            if id == write_geometry::SUM_UUID {
                let mut r=Read(d.data);
                if r.byte()?!=0x10 || xyz(&mut r)?!=Vec3::zero() {return Err(unsupported("B-Rep sum surface needs canonical extrusion base"));}
                let lo=xyz(&mut r)?;let hi=xyz(&mut r)?;
                if lo.x>hi.x||lo.y>hi.y||lo.z>hi.z{return Err(bad("invalid native sum bbox"));}
                let (a,ar)=class(r.expect(CLASS)?)?;
                let (b,br)=class(r.expect(CLASS)?)?;
                r.done()?;d.check(&[&d.data[..73]])?;
                let profile=line(a,ar,3)?;let rail=line(b,br,3)?;
                if rail.geometry.is_some()||rail.nurbs||rail.a!=Vec3::zero() {return Err(unsupported("native sum support needs a full displacement line"));}
                let geometry=profile.geometry.as_ref().ok_or_else(||unsupported("native sum curve profile"))?;
                let p=scaled_curve(geometry,scale);
                let native=match p{
                    Curve3D::Arc{..} if rail.domain==[0.,1.]=>Native3dmFaceSupport::SweptArc{profile:p,displacement:rail.b*scale},
                    Curve3D::Circle{mut frame,radius}=>{
                        let displacement=rail.b*scale;
                        let height=rail.domain[1]-rail.domain[0];
                        if (displacement-frame.normal*height).length()>1e-9{return Err(unsupported("native cylinder rail does not match its axial domain"))}
                        frame.origin=frame.origin-frame.normal*rail.domain[0];
                        Native3dmFaceSupport::Cylinder{frame,radius}
                    },
                    _=>return Err(unsupported("native sum support needs an arc or circular cylinder")),
                };
                return Ok(Chart{native,affine:None,u:profile.domain,v:rail.domain});
            }
            if id == PLANE {
                d.check(&[d.data])?;
                let mut r = Read(d.data);
                let ver = r.byte()?;
                if !matches!(ver, 0x10 | 0x11) {
                    return Err(unsupported("plane surface record version"));
                }
                let o = xyz(&mut r)?;
                let x = xyz(&mut r)?;
                let y = xyz(&mut r)?;
                let n = xyz(&mut r)?;
                let eq = xyz(&mut r)?;
                let offset = r.f64()?;
                if eq != n
                    || (eq.dot(o) + offset).abs()
                        > 128. * f64::EPSILON * (eq.dot(o).abs() + offset.abs()).max(1.)
                {
                    return Err(bad("inconsistent native plane equation"));
                }
                let u = dom(&mut r)?;
                let v = dom(&mut r)?;
                let eu = if ver == 0x11 { dom(&mut r)? } else { u };
                let ev = if ver == 0x11 { dom(&mut r)? } else { v };
                r.done()?;
                let base = o * scale;
                let frame = RigidPlacement::try_from(Plane {
                    origin: base,
                    x_axis: x,
                    y_axis: y,
                    normal: n,
                })?
                .frame();
                let p = base + x * (eu[0] * scale) + y * (ev[0] * scale);
                // p is source chart (umin,vmin), not necessarily the native plane origin.
                return Ok(Chart {
                    native: Native3dmFaceSupport::Plane {
                        plane_m: frame,
                        u_domain: u,
                        v_domain: v,
                        u_extents: eu,
                        v_extents: ev,
                    },
                    affine: Some(AffineChart {
                        frame,
                        p,
                        du: x * ((eu[1] - eu[0]) * scale),
                        dv: y * ((ev[1] - ev[0]) * scale),
                    }),
                    u,
                    v,
                });
            }
            let Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface: s }) =
                geom(id, d, 8)?
            else {
                return Err(unsupported("non-NURBS face support"));
            };
            if authored_engineering || write_geometry::natural_rim(&s) {
                let (ua,ub)=s.domain_u(); let (va,vb)=s.domain_v();
                let mut native=s;
                for p in &mut native.control_points {p.pos=p.pos*scale;}
                return Ok(Chart{native:Native3dmFaceSupport::Nurbs(native),affine:None,u:[ua,ub],v:[va,vb]});
            }
            if (s.degree_u, s.degree_v, s.num_u, s.num_v) != (1, 1, 2, 2) {
                return Err(unsupported("surface lacks affine planar certificate"));
            }
            // A common rational weight is not sufficient: native H / w can
            // round away a nonzero coefficient before this classifier sees it.
            if s.control_points.iter().any(|p| p.weight != 1.) {
                return Err(unsupported(
                    "native bilinear B-Rep support requires all unit weights",
                ));
            }
            let [p0, pv, pu, puv]: [Vec3; 4] = s
                .control_points
                .iter()
                .map(|p| p.pos)
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| bad("bilinear control net"))?;
            let a = pu - p0;
            let b = pv - p0;
            if !write_geometry::exact_bilinear_affine([p0, pv, pu, puv])? {
                // Keep the original tensor-product map. For a bilinear regular
                // surface each constant-u or constant-v trace is exactly a line;
                // the v2 validator separately proves the complete patch regular.
                let u = [s.knots_u[1], s.knots_u[2]];
                let v = [s.knots_v[1], s.knots_v[2]];
                let mut native = s;
                for cp in &mut native.control_points {
                    cp.pos = cp.pos * scale;
                    if ![cp.pos.x, cp.pos.y, cp.pos.z]
                        .into_iter()
                        .all(f64::is_finite)
                    {
                        return Err(bad("non-finite converted support"));
                    }
                }
                if scale != 1. {
                    let cp = &native.control_points;
                    if write_geometry::exact_bilinear_affine([
                        cp[0].pos, cp[1].pos, cp[2].pos, cp[3].pos,
                    ])? {
                        return Err(unsupported(
                            "unit conversion would erase non-affine native B-Rep support",
                        ));
                    }
                }
                return Ok(Chart {
                    native: Native3dmFaceSupport::Nurbs(native),
                    affine: None,
                    u,
                    v,
                });
            }
            let p = p0 * scale;
            let a = a * scale;
            let b = b * scale;
            if ![p.x, p.y, p.z, a.x, a.y, a.z, b.x, b.y, b.z]
                .into_iter()
                .all(f64::is_finite)
            {
                return Err(bad("non-finite affine chart after scaling"));
            }
            let x = a.normalize();
            let normal = a.cross(b).normalize();
            let y = normal.cross(x);
            if normal.length() < 0.99 || !a.length().is_finite() || !b.length().is_finite() {
                return Err(unsupported("degenerate affine support"));
            }
            let mut frame = Plane {
                origin: p,
                x_axis: x,
                y_axis: y,
                normal,
            };
            let u = [s.knots_u[1], s.knots_u[2]];
            let v = [s.knots_v[1], s.knots_v[2]];
            // Canonicalize the orthonormal chart once, not the world-space solid.
            // Two directions specify a CAD plane; its Y axis and projected X
            // are derived. Refuse ill-conditioned frames that cannot settle.
            let mut stable = false;
            for _ in 0..16 {
                let z = frame.normal.normalize();
                let x0 = frame.x_axis.normalize();
                let y = z.cross(x0).normalize();
                let x = y.cross(z);
                let next = Plane {
                    origin: p,
                    x_axis: x,
                    y_axis: y,
                    normal: z,
                };
                if next == frame {
                    stable = true;
                    break;
                }
                frame = next;
            }
            if !stable {
                return Err(unsupported("unstable planar reference directions"));
            }
            let mut native = s;
            for cp in &mut native.control_points {
                cp.pos = cp.pos * scale;
            }
            Ok(Chart {
                native: Native3dmFaceSupport::Nurbs(native),
                affine: Some(AffineChart {
                    frame,
                    p,
                    du: a,
                    dv: b,
                }),
                u,
                v,
            })
        }
        fn lift(&self, q: Vec3) -> R<([f64; 2], Vec3)> {
            if q.x < self.u[0] || q.x > self.u[1] || q.y < self.v[0] || q.y > self.v[1] {
                return Err(bad("trim outside support"));
            }
            let Some(ch) = &self.affine else {
                return match &self.native {
                    Native3dmFaceSupport::Nurbs(s) => Ok(([q.x, q.y], s.evaluate(q.x, q.y))),
                    Native3dmFaceSupport::SweptArc{profile:Curve3D::Arc{frame,radius,..},displacement} =>
                        Ok(([q.x,q.y],write_geometry::arc_point(*frame,*radius,q.x)+*displacement*q.y)),
                    Native3dmFaceSupport::Cylinder{frame,radius}=>Ok(([q.x,q.y],write_geometry::arc_point(*frame,*radius,q.x)+frame.normal*q.y)),
                    Native3dmFaceSupport::Sphere{frame,radius}=>{
                        let(s,c)=q.y.sin_cos();Ok(([q.x,q.y],frame.origin+(write_geometry::arc_point(*frame,*radius,q.x)-frame.origin)*c+frame.normal*(*radius*s)))
                    },
                    _ => Err(bad("missing native surface chart")),
                };
            };
            let v = ch.du * ((q.x - self.u[0]) / (self.u[1] - self.u[0]))
                + ch.dv * ((q.y - self.v[0]) / (self.v[1] - self.v[0]));
            Ok(([v.dot(ch.frame.x_axis), v.dot(ch.frame.y_axis)], ch.p + v))
        }
    }
    pub(super) fn unit_scale(u: u32) -> R<f64> {
        crate::brep::v2::session_document::native_document_unit_factor(u)
            .ok_or_else(|| unsupported("B-Rep length unit not mapped to metres"))
    }
    struct V {
        pt: Vec3,
        edges: Vec<usize>,
    }
    struct E {
        crv: usize,
        verts: [usize; 2],
        trims: Vec<usize>,
        range: [f64; 2],
    }
    struct T {
        crv: usize,
        verts: [usize; 2],
        edge: usize,
        rev: bool,
        boundary: bool,
        kind: u32,
        lp: usize,
        range: [f64; 2],
    }
    struct L {
        trims: Vec<usize>,
        ty: u32,
        face: usize,
    }
    struct F {
        reversed: bool,
        loops: Vec<usize>,
        surf: usize,
    }
    #[cfg(test)]
    pub(super) fn body(
        d: Chunk<'_>,
        id: [u8; 16],
        unit: u32,
    ) -> R<(BrepBodyV2, Native3dmBrepSource)> {
        body_engineering(d,id,unit,false)
    }
    pub(super) fn body_engineering(d:Chunk<'_>,id:[u8;16],unit:u32,authored_engineering:bool)->R<(BrepBodyV2,Native3dmBrepSource)> {
        let scale = unit_scale(unit)?;
        let mut p = Read(d.data);
        let vers = p.byte()?;
        if !matches!(vers, 0x32 | 0x33) {
            return Err(unsupported("B-Rep record version"));
        }
        let c2 = slots(p.expect(ANON)?, |id, d| line(id, d, 2))?;
        let edge_slots=p.expect(ANON)?;
        let chart_slots=p.expect(ANON)?;
        // Only a digest-bound, single actual NURBS support may use the new
        // full tensor preserving reader. Existing closed/multiple analytic
        // supports and external affine classification stay on their old path.
        let natural_authored=if authored_engineering {
            let mut probe=Read(chart_slots.data);
            if probe.byte()?==0x10 && idx(&mut probe)?==1 && probe.u32()?==1{
                let (surface_class,_)=class(probe.expect(CLASS)?)?;
                surface_class==UUID_SURFACE
            }else{false}
        }else{false};
        let c3 = slots(edge_slots, |id, d| line_engineering(id,d,3,natural_authored))?;
        let charts = slots(chart_slots, |id, d| Chart::extract_engineering(id,d,scale,natural_authored))?;
        let v = rows(
            p.expect(ANON)?,
            40,
            &[0x10],
            |r| {
                let pt = xyz(r)? * scale;
                let edges = list(r)?;
                let _tol = r.f64()?;
                Ok(V { pt, edges })
            },
            |_, _, _| Ok(()),
        )?;
        let e = rows(
            p.expect(ANON)?,
            64,
            &[0x10],
            |r| {
                let crv = idx(r)?;
                if bool32(r)? {
                    return Err(unsupported("reverse edge proxy"));
                }
                let range = dom(r)?;
                let verts = [idx(r)?, idx(r)?];
                let trims = list(r)?;
                let _tol = r.f64()?;
                if dom(r)? != range {
                    return Err(unsupported("reparametrized edge"));
                }
                Ok(E {
                    crv,
                    verts,
                    trims,
                    range,
                })
            },
            |_, _, _| Ok(()),
        )?;
        let t = rows(
            p.expect(ANON)?,
            132,
            &[0x10],
            |r| {
                let crv = idx(r)?;
                let range = dom(r)?;
                let raw_edge=r.i32()?;
                let edge=if raw_edge==-1{usize::MAX}else if raw_edge>=0 && raw_edge as usize<=MAX_CVS {raw_edge as usize}else{return Err(bad("invalid trim edge index"));};
                let verts = [idx(r)?, idx(r)?];
                let rev = bool32(r)?;
                let kind=r.u32()?;
                let boundary=match kind{1=>true,2|3|4=>false,_=>return Err(unsupported("unsupported trim type"))};
                if (edge==usize::MAX)!=(kind==4) {return Err(bad("singular trim must reference no edge"));}
                let _iso = r.u32()?;
                let lp = idx(r)?;
                r.take(16)?;
                if dom(r)? != range || r.take(32)?.iter().any(|x| *x != 0) {
                    return Err(unsupported("nonstandard trim proxy"));
                }
                r.take(16)?;
                Ok(T {
                    crv,
                    range,
                    edge,
                    verts,
                    rev,
                    boundary,
                    kind,
                    lp,
                })
            },
            |_, _, _| Ok(()),
        )?;
        let l = rows(
            p.expect(ANON)?,
            16,
            &[0x10],
            |r| {
                let trims = list(r)?;
                let ty = r.u32()?;
                let face = idx(r)?;
                Ok(L { trims, ty, face })
            },
            |_, _, _| Ok(()),
        )?;
        let mut face_uuids = Vec::new();
        let f = rows(
            p.expect(ANON)?,
            20,
            &[0x11, 0x12],
            |r| {
                let loops = list(r)?;
                let surf = idx(r)?;
                let reversed = bool32(r)?;
                if r.i32()? != 0 {
                    return Err(unsupported("per-face render material channel"));
                }
                Ok(F {
                    loops,
                    surf,
                    reversed,
                })
            },
            |ver, n, r| {
                let mut seen = BTreeSet::new();
                for _ in 0..n {
                    let uuid = r.bytes::<16>()?;
                    if uuid != [0; 16] && !seen.insert(uuid) {
                        return Err(bad("duplicate source face UUID"));
                    }
                    face_uuids.push(uuid);
                }
                if ver == 0x12 {
                    match r.byte()? {
                        0 => {}
                        1 => return Err(unsupported("per-face colors")),
                        _ => return Err(bad("invalid per-face color flag")),
                    }
                }
                Ok(())
            },
        )?;
        let bbox = p.take(48)?;
        for _ in 0..2 {
            let msh = p.expect(ANON)?;
            if msh.data.len() != f.len() || msh.data.iter().any(|b| *b != 0) {
                return Err(unsupported("attached mesh caches"));
            }
            msh.check(&[msh.data])?;
        }
        let solid = p.take(4)?;
        if !matches!(
            u32::from_le_bytes(solid.try_into().map_err(|_| bad("solid flag"))?),
            0 | 1
        ) {
            return Err(unsupported("open or reversed B-Rep"));
        }
        if vers == 0x33 {
            let region = p.expect(ANON)?;
            if region.data != [1, 0, 0, 0, 1, 0, 0, 0, 0] {
                return Err(unsupported("nonempty region topology"));
            }
            region.check(&[region.data])?;
        }
        p.done()?;
        d.check(&[&[vers], bbox, solid])?;
        if f.is_empty() || v.is_empty() || l.is_empty() || t.is_empty() || e.is_empty() {
            return Err(bad("empty shell"));
        }
        let pr = id.iter().map(|b| format!("{b:02x}")).collect::<String>();
        if let [chart]=charts.as_slice() {
            if let Native3dmFaceSupport::Sphere{frame,radius}=chart.native {
                return sphere_body(pr,frame,radius,&c2,&c3,&v,&e,&t,&l,&f,solid,scale);
            }
        }
        if t.iter().any(|tr|tr.kind==4){return Err(unsupported("singular trims require a certified closed sphere"));}
        let key = |kind: &str, i: usize| format!("{pr}:{kind}:{i}");
        let mut body = BrepBodyV2 {
            schema: BrepSchemaV2::V2,
            id: BodyId(pr.clone()),
            placement: RigidPlacement::try_from(Plane::xy())?,
            vertices: vec![],
            edges: vec![],
            coedges: vec![],
            loops: vec![],
            faces: vec![],
            shells: vec![],
        };
        for (i, node) in v.iter().enumerate() {
            let mut seen = BTreeSet::new();
            for &j in &node.edges {
                let edge=at(&e,j)?;
                if !edge.verts.contains(&i)||(!seen.insert(j)&&edge.verts!=[i,i]) {
                    return Err(bad("invalid vertex-edge adjacency"));
                }
                // OpenNURBS lists both ends of a closed circle at its single
                // persistent vertex; all other edge incidence is unique.
                let expected=if edge.verts==[i,i]{2}else{1};
                if node.edges.iter().filter(|&&k|k==j).count()!=expected{return Err(bad("invalid vertex-edge multiplicity"));}

            }
            if seen.is_empty() {
                return Err(bad("unreferenced vertex"));
            }
            body.vertices.push(Vertex {
                id: VertexId(key("v", i)),
                position: node.pt,
            });
        }
        let engineering=authored_engineering||c3.iter().any(|g|g.geometry.is_some())||charts.iter().any(|c|match &c.native{
            Native3dmFaceSupport::Plane{plane_m,..}=>[plane_m.x_axis,plane_m.y_axis,plane_m.normal].iter().any(|v|[v.x,v.y,v.z].iter().any(|a|*a!=0.&&a.abs()!=1.)),
            Native3dmFaceSupport::Nurbs(s)=>write_geometry::natural_rim(s),
            Native3dmFaceSupport::SweptArc{..}|Native3dmFaceSupport::Cylinder{..}|Native3dmFaceSupport::Sphere{..}=>true,
        });
        let normalized = ParameterRange { min: 0., max: 1. };
        for (i, edge) in e.iter().enumerate() {
            let [a, b] = edge.verts;
            let g = at(&c3, edge.crv)?;
            if (a == b&&!matches!(g.geometry,Some(Curve3D::Circle{..}))) || !at(&v, a)?.edges.contains(&i) || !at(&v, b)?.edges.contains(&i) {
                return Err(bad("edge endpoint back-reference mismatch"));
            }
            if g.domain != edge.range {
                return Err(unsupported("partially used edge curve"));
            }
            if if g.geometry.is_some() {(g.a*scale).distance(v[a].pt)>1e-9||(g.b*scale).distance(v[b].pt)>1e-9}
                else {g.a * scale != v[a].pt || g.b * scale != v[b].pt} {
                return Err(bad("edge curve does not meet its declared vertices"));
            }
            let expected = match edge.trims.as_slice() {
                [_] => true,
                [a, b] if a != b => false,
                _ => return Err(bad("non-manifold or duplicate edge uses")),
            };
            if edge.trims.iter().any(|&n| {
                t.get(n)
                    .is_none_or(|t| t.edge != i || t.boundary != expected)
            }) {
                return Err(bad("edge boundary type or trim back-reference mismatch"));
            }
            body.edges.push(Edge {
                id: EdgeId(key("e", i)),
                start: VertexId(key("v", a)),
                end: VertexId(key("v", b)),
                curve: if let Some(c)=&g.geometry {scaled_curve(c,scale)} else {Curve3D::Line{start:v[a].pt,end:v[b].pt}},
                domain: if g.geometry.is_some(){ParameterRange{min:g.domain[0],max:g.domain[1]}}else{normalized},
            });
        }
        let mut neighbor = vec![vec![]; f.len()];
        for (i, tr) in t.iter().enumerate() {
            let edge = at(&e, tr.edge)?;
            if !edge.trims.contains(&i) {
                return Err(bad("trim not in edge back-references"));
            }
            let twin = edge.trims.iter().copied().find(|&j| j != i);
            let lo = at(&l, tr.lp)?;
            if !lo.trims.contains(&i) {
                return Err(bad("trim not in source loop"));
            }
            let face = at(&f, lo.face)?;
            if let Some(j) = twin {
                let other = at(&l, at(&t, j)?.lp)?.face;
                at(&f, other)?;
                neighbor[lo.face].push(other);
            }
            let chart = at(&charts, face.surf)?;
            let g = at(&c2, tr.crv)?;
            if tr.range != g.domain {
                return Err(unsupported("partially used 2D trim"));
            }
            let a = edge.verts[usize::from(tr.rev)];
            let b = edge.verts[usize::from(!tr.rev)];
            // The source reversal is relative to the underlying surface, not its face.
            // On a reversed face material runs against the authored trim.
            let reversed = tr.rev ^ face.reversed;
            if tr.verts != [a, b] {
                return Err(bad("inconsistent native trim endpoints"));
            }
            if let Some(j) = twin {
                let peer = at(&t, j)?;
                let peer_face = at(&f, at(&l, peer.lp)?.face)?;
                if reversed == (peer.rev ^ peer_face.reversed) {
                    return Err(bad("inconsistent material-side twin traversal"));
                }
            }
            if chart.affine.is_none() && (g.geometry.is_some() || g.a.x != g.b.x && g.a.y != g.b.y) {
                return Err(unsupported("non-isoparametric trim of a curved surface"));
            }
            let direct_plane=matches!(&chart.native,Native3dmFaceSupport::Plane{u_domain,v_domain,u_extents,v_extents,..} if u_domain==u_extents && v_domain==v_extents);
            let lift=|q:Vec3|->R<Vec3>{
                if engineering && direct_plane {
                    let Native3dmFaceSupport::Plane{plane_m,..}=&chart.native else {unreachable!()};
                    if q.x<chart.u[0]-1e-9/scale||q.x>chart.u[1]+1e-9/scale||q.y<chart.v[0]-1e-9/scale||q.y>chart.v[1]+1e-9/scale{return Err(bad("trim outside native support"));}
                    Ok(plane_m.origin+plane_m.x_axis*(q.x*scale)+plane_m.y_axis*(q.y*scale))
                } else {Ok(chart.lift(q)?.1)}
            };
            let wa=lift(g.a)?;let wb=lift(g.b)?;
            // Both maps are affine on this closed interval, hence matching
            // endpoints certify the entire lift. Never use display samples.
            let tol = if engineering {1e-9} else {(v[a].pt.distance(v[b].pt) * 1e-12).min(1e-10)};
            if !(wa.distance(v[a].pt) <= tol && wb.distance(v[b].pt) <= tol) {
                return Err(bad("trim lift disagrees with its topological edge"));
            }
            let (aa, bb) = if engineering && direct_plane {([g.a.x*scale,g.a.y*scale],[g.b.x*scale,g.b.y*scale])} else if let Some(ch) = &chart.affine {
                let project = |point: Vec3| {
                    let d = point - ch.frame.origin;
                    [d.dot(ch.frame.x_axis), d.dot(ch.frame.y_axis)]
                };
                (project(v[a].pt), project(v[b].pt))
            } else {
                ([g.a.x, g.a.y], [g.b.x, g.b.y])
            };
            let (aa, bb) = if face.reversed { (bb, aa) } else { (aa, bb) };
            body.coedges.push(Coedge {
                id: CoedgeId(key("t", i)),
                edge: EdgeId(key("e", tr.edge)),
                twin: twin.map(|j| CoedgeId(key("t", j))),
                orientation: if reversed {
                    Orientation::Reversed
                } else {
                    Orientation::Forward
                },
                pcurve: if g.geometry.is_some(){
                    if !direct_plane{return Err(unsupported("curved native trim must use a Euclidean plane"));}
                    planar_arc(g,scale,face.reversed)?
                }else{PCurve2D::Line {start:aa,end:bb,domain:normalized}},
            });
        }
        let mut seen = BTreeSet::new();
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            if seen.insert(i) {
                stack.extend(neighbor[i].iter().copied());
            }
        }
        if seen.len() != f.len() {
            return Err(unsupported(
                "multiple components need separate shell classification",
            ));
        }
        for (i, lp) in l.iter().enumerate() {
            let face = at(&f, lp.face)?;
            let single_circle=lp.trims.len()==1&&matches!(at(&c3,at(&e,at(&t,lp.trims[0])?.edge)?.crv)?.geometry,Some(Curve3D::Circle{..}));
            if !face.loops.contains(&i) || (!single_circle&&lp.trims.len() < 3) {
                return Err(bad("invalid loop ownership or arity"));
            }
            let mut seen = BTreeSet::new();
            for &tr in &lp.trims {
                if at(&t, tr)?.lp != i || !seen.insert(tr) {
                    return Err(bad("duplicate or foreign trim"));
                }
            }
            let mut coedges: Vec<_> = lp.trims.iter().map(|&j| CoedgeId(key("t", j))).collect();
            if face.reversed {
                coedges.reverse();
            }
            body.loops.push(Loop {
                id: LoopId(key("l", i)),
                coedges,
            });
        }
        for (i, face) in f.iter().enumerate() {
            let ch = at(&charts, face.surf)?;
            let mut outer = None;
            let mut inner_loops = vec![];
            let mut seen = BTreeSet::new();
            for &j in &face.loops {
                let lp = at(&l, j)?;
                if lp.face != i || !seen.insert(j) {
                    return Err(bad("foreign or duplicate loop"));
                }
                let lid = LoopId(key("l", j));
                match lp.ty {
                    1 => {
                        if outer.replace(lid).is_some() {
                            return Err(bad("multiple outer loops"));
                        }
                    }
                    2 => inner_loops.push(lid),
                    _ => return Err(unsupported("slit or nonstandard loop")),
                }
            }
            if outer.is_none() {
                return Err(bad("missing outer loop"));
            }
            // Store the tight domain of retained trims, not the generally
            // larger rectangle of the untrimmed supporting surface.
            let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
            for &j in &face.loops {
                for &k in &l[j].trims {
                    let bounds=match &body.coedges[k].pcurve {
                        PCurve2D::Line{start,end,..} => [[start[0].min(end[0]),start[1].min(end[1])],[start[0].max(end[0]),start[1].max(end[1])]],
                        PCurve2D::Arc{center,radius,angles,..}=>write_geometry::native_arc_bounds(*center,*radius,*angles),
                        _=>return Err(unsupported("unsupported trim bounds")),
                    };
                    for n in 0..2 {lo[n]=lo[n].min(bounds[0][n]);hi[n]=hi[n].max(bounds[1][n]);}
                }
            }
            if engineering && matches!(&ch.native,Native3dmFaceSupport::Plane{u_domain,v_domain,u_extents,v_extents,..} if u_domain==u_extents&&v_domain==v_extents) {
                if lo[0]<ch.u[0]*scale-1e-9||hi[0]>ch.u[1]*scale+1e-9||lo[1]<ch.v[0]*scale-1e-9||hi[1]>ch.v[1]*scale+1e-9{return Err(bad("native trim exceeds authored plane"));}
                lo=[ch.u[0]*scale,ch.v[0]*scale];hi=[ch.u[1]*scale,ch.v[1]*scale];
            }
            let domain = SurfaceDomain {
                u: ParameterRange {
                    min: lo[0],
                    max: hi[0],
                },
                v: ParameterRange {
                    min: lo[1],
                    max: hi[1],
                },
            };
            body.faces.push(Face {
                id: FaceId(if face_uuids[i] == [0; 16] {
                    key("f", i)
                } else {
                    format!(
                        "{pr}:face:{}",
                        face_uuids[i]
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<String>()
                    )
                }),
                surface: match (&ch.affine, &ch.native) {
                    (Some(a), _) => Surface3D::Plane { frame: a.frame },
                    (None, Native3dmFaceSupport::Nurbs(s)) => {
                        Surface3D::NurbsSurface { surface: s.clone() }
                    }
                    (None,Native3dmFaceSupport::SweptArc{profile,displacement})=>Surface3D::ExtrudedSurface{profile:profile.clone(),displacement:*displacement},
                    (None,Native3dmFaceSupport::Cylinder{frame,radius})=>Surface3D::Cylinder{frame:*frame,radius:*radius},
                    _ => return Err(bad("missing support transform")),
                },
                orientation: if face.reversed {
                    Orientation::Reversed
                } else {
                    Orientation::Forward
                },
                domain,
                outer_loop: outer,
                inner_loops,
            });
        }
        let open = t.iter().any(|tr| tr.boundary);
        if open && solid != 0u32.to_le_bytes() {
            return Err(bad("solid marker contradicts free boundaries"));
        }
        body.shells.push(Shell {
            id: ShellId(key("s", 0)),
            kind: if open {
                ShellKind::Open
            } else {
                ShellKind::Outer
            },
            faces: body.faces.iter().map(|f| f.id.clone()).collect(),
        });
        if natural_authored {
            if !open||body.faces.len()!=1||!matches!(body.faces[0].surface,Surface3D::NurbsSurface{..}){return Err(unsupported("authored natural tensor requires one open face"));}
            validate::certify_native_natural_sheet(&body,1e-9)?;
        } else {
            validate::validate(&body, 1e-9)?;
        }
        // Archive ownership was validated above. Preserve each source 2D basis,
        // its directed parameter interval and original face chart even where the
        // editable v2 equivalent uses a canonical plane in metre coordinates.
        let trims = t
            .iter()
            .map(|tr| -> R<_> {
                let g = &c2[tr.crv];
                let domain = ParameterRange {
                    min: g.domain[0],
                    max: g.domain[1],
                };
                let start = [g.a.x, g.a.y];
                let end = [g.b.x, g.b.y];
                let curve = if g.geometry.is_some(){planar_arc(g,1.,false)?}else if g.nurbs {
                    PCurve2D::NurbsCurve {
                        degree: 1,
                        knots: vec![domain.min, domain.min, domain.max, domain.max],
                        control_points: vec![
                            WeightedUv {
                                position: start,
                                weight: 1.,
                            },
                            WeightedUv {
                                position: end,
                                weight: 1.,
                            },
                        ],
                        domain,
                    }
                } else {
                    PCurve2D::Line { start, end, domain }
                };
                Ok(Native3dmTrimSource {
                    face_index: l[tr.lp].face,
                    loop_index: tr.lp,
                    edge_index: tr.edge,
                    curve_2d_index: tr.crv,
                    reversed_edge: tr.rev,
                    curve,
                })
            })
            .collect::<R<Vec<_>>>()?;
        let edges = e
            .iter()
            .map(|e| -> R<_> {
                let g = at(&c3, e.crv)?;
                let domain = ParameterRange {
                    min: e.range[0],
                    max: e.range[1],
                };
                let (a, b) = (g.a * scale, g.b * scale);
                let curve = if let Some(c)=&g.geometry {scaled_curve(c,scale)} else if g.nurbs {
                    Curve3D::NurbsCurve {
                        curve: NurbsCurve::new(
                            1,
                            vec![domain.min, domain.min, domain.max, domain.max],
                            vec![ControlPoint::new(a, 1.), ControlPoint::new(b, 1.)],
                            false,
                        )?,
                    }
                } else {
                    Curve3D::Line { start: a, end: b }
                };
                Ok(Native3dmEdgeSource {
                    curve_index: e.crv,
                    vertex_indices: e.verts,
                    domain,
                    curve,
                })
            })
            .collect::<R<Vec<_>>>()?;
        let source = Native3dmBrepSource {
            face_reversed: f.iter().map(|face| face.reversed).collect(),
            edges,
            supports: charts.into_iter().map(|ch| ch.native).collect(),
            face_surface_indices: f.iter().map(|x| x.surf).collect(),
            trims,
        };
        Ok((body, source))
    }

    // A full native sphere has a standard one-face, one-seam representation
    // in OpenNURBS. Verify its complete singular/seam topology and actual
    // meridian carrier; then reconstruct TOMO's equivalent two hemispheres.
    fn sphere_body(pr:String,frame:Plane,radius:f64,c2:&[Line],c3:&[Line],v:&[V],e:&[E],t:&[T],l:&[L],f:&[F],solid:&[u8],scale:f64)->R<(BrepBodyV2,Native3dmBrepSource)> {
        let pole=std::f64::consts::FRAC_PI_2;let tau=std::f64::consts::TAU;
        if (c2.len(),c3.len(),v.len(),e.len(),t.len(),l.len(),f.len())!=(4,1,2,1,4,1,1)||solid!=1u32.to_le_bytes()||
            f[0].reversed||f[0].loops!=[0]||f[0].surf!=0||l[0].face!=0||l[0].ty!=1||l[0].trims!=[0,1,2,3]||
            e[0].crv!=0||e[0].verts!=[0,1]||e[0].trims!=[1,3]||e[0].range!=[-pole,pole]||
            v[0].edges!=[0]||v[1].edges!=[0]||
            v[0].pt.distance(frame.origin-frame.normal*radius)>1e-9||v[1].pt.distance(frame.origin+frame.normal*radius)>1e-9 {
            return Err(unsupported("sphere standard B-Rep topology does not match the complete meridian and its singular poles"));
        }
        let seam=scaled_curve(c3[0].geometry.as_ref().ok_or_else(||bad("sphere meridian master missing"))?,scale);
        let Curve3D::Arc{frame:meridian,radius:r,angles}=seam.clone() else{return Err(bad("sphere meridian master must be a real arc"));};
        if meridian.origin.distance(frame.origin)>1e-9||meridian.x_axis.distance(frame.x_axis)>1e-9||meridian.y_axis.distance(frame.normal)>1e-9||(r-radius).abs()>1e-9||angles!= (ParameterRange{min:-pole,max:pole}){return Err(bad("sphere seam differs from revolved meridian"));}
        let uv=[[0.,-pole],[tau,-pole],[tau,pole],[0.,pole]];
        let mut trims=vec![];
        for (i,(edge,verts,rev,kind)) in [(usize::MAX,[0,0],false,4),(0,[0,1],false,3),(usize::MAX,[1,1],false,4),(0,[1,0],true,3)].into_iter().enumerate(){
            let tr=&t[i];let c=&c2[i];
            if tr.crv!=i||tr.lp!=0||tr.edge!=edge||tr.verts!=verts||tr.rev!=rev||tr.kind!=kind||c.geometry.is_some()||
                c.a!=Vec3::new(uv[i][0],uv[i][1],0.)||c.b!=Vec3::new(uv[(i+1)%4][0],uv[(i+1)%4][1],0.)||c.domain!=tr.range {
                return Err(bad("sphere trim does not match its complete periodic or singular boundary"));
            }
            trims.push(Native3dmTrimSource{face_index:0,loop_index:0,edge_index:edge,curve_2d_index:i,reversed_edge:rev,
                curve:PCurve2D::Line{start:uv[i],end:uv[(i+1)%4],domain:ParameterRange{min:c.domain[0],max:c.domain[1]}}});
        }
        let mut body=crate::brep::v2::primitives::create_sphere(BodyId(pr.clone()),RigidPlacement::try_from(frame)?,radius)?;
        // Native standard UUID row labels when no authored identity is
        // present; digest-bound authored labels may subsequently be restored.
        body=super::authored_identity::to_world(&body)?;
        let _=pr;
        let source=Native3dmBrepSource{face_reversed:vec![false],edges:vec![Native3dmEdgeSource{curve_index:0,vertex_indices:[0,1],domain:ParameterRange{min:-pole,max:pole},curve:seam}],
            supports:vec![Native3dmFaceSupport::Sphere{frame,radius}],face_surface_indices:vec![0],trims};
        Ok((body,source))
    }

    #[cfg(test)]
    mod affine_native_classification_tests {
        use super::*;

        fn classify_scaled(raw: &[u8], scale: f64) -> R<Chart> {
            let mut r = Read(raw);
            let (id, d) = class(r.expect(CLASS)?)?;
            assert_eq!(id, UUID_SURFACE);
            r.done()?;
            Chart::extract(id, d, scale)
        }

        fn classify(raw: &[u8]) -> R<Chart> {
            classify_scaled(raw, 1.)
        }

        #[test]
        fn native_chart_refuses_nonunit_brep_support_and_nonaffine_unit_collapse() {
            let rational = include_bytes!(
                "affine_predicate_fixtures/nonunit-rational-brep-support.bin"
            );
            let mut r = Read(rational);
            let (id, d) = class(r.expect(CLASS).unwrap()).unwrap();
            let Native3dmGeometry::Surface(Surface3D::NurbsSurface { surface }) =
                geom(id, d, 8).unwrap()
            else {
                panic!("standalone rational NURBS route was changed");
            };
            assert!(surface.control_points.iter().all(|c| {
                c.weight == 3. && c.pos.z.to_bits() == (1.0f64 / 3.).to_bits()
            }));
            assert!(matches!(
                classify(rational),
                Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("unit weights")
            ));

            let unit_sensitive = include_bytes!(
                "affine_predicate_fixtures/units-collapse-nonaffine-mm.bin"
            );
            assert!(classify(unit_sensitive).unwrap().affine.is_none());
            assert!(matches!(
                classify_scaled(unit_sensitive, unit_scale(2).unwrap()),
                Err(BrepV2Error::UnsupportedInterchange(reason)) if reason.contains("erase non-affine")
            ));
        }

        #[test]
        fn native_chart_exact_affine_planes_are_not_inferred_from_rounded_differences() {
            let original = include_bytes!("affine_predicate_fixtures/affine.bin");
            let c = classify(original).unwrap();
            assert!(
                c.affine.is_some(),
                "exact affine control net must stay supported"
            );
            assert_eq!((c.u, c.v), ([-2., 3.], [1., 7.]));

            let tiny = include_bytes!("affine_predicate_fixtures/tiny-warp.bin");
            let clear = include_bytes!("affine_predicate_fixtures/clear-warp.bin");
            let trapezoid = include_bytes!(
                "affine_predicate_fixtures/planar-nonaffine-trapezoid.bin"
            );
            for authored in [tiny.as_slice(), clear.as_slice(), trapezoid.as_slice()] {
                let c = classify(authored).unwrap();
                assert!(
                    c.affine.is_none(),
                    "non-affine native support must not enter the plane branch"
                );
                let Native3dmFaceSupport::Nurbs(s) = c.native else {
                    panic!("original exact tensor class was lost");
                };
                assert_eq!((s.domain_u(), s.domain_v()), ((-2., 3.), (1., 7.)));
            }
            let c = classify(tiny).unwrap();
            let Native3dmFaceSupport::Nurbs(s) = c.native else {
                panic!("tiny native warp flattened")
            };
            assert_eq!(
                s.control_points[0].pos.z.to_bits(),
                (2.0f64).powi(-54).to_bits()
            );
        }
    }
