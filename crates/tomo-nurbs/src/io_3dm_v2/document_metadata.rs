    use super::*;
    use std::collections::BTreeMap;

    pub type ArchiveUuid = [u8; 16];
    const ANON: u32 = 0x40008000;
    const NIL: ArchiveUuid = [0; 16];
    const MATERIAL: ArchiveUuid = [
        188, 219, 181, 96, 96, 230, 211, 17, 191, 228, 0, 16, 131, 1, 34, 240,
    ];
    const GROUP: ArchiveUuid = [
        151, 159, 29, 114, 69, 54, 196, 68, 139, 230, 178, 207, 105, 125, 37, 206,
    ];
    const DEFINITION: ArchiveUuid = [
        246, 191, 248, 38, 24, 38, 127, 65, 161, 88, 21, 61, 100, 169, 73, 137,
    ];
    pub(super) const INSTANCE: ArchiveUuid = [
        56, 182, 207, 249, 212, 185, 64, 67, 135, 227, 197, 110, 120, 101, 217, 106,
    ];
    #[derive(Debug, Clone, PartialEq, serde::Serialize)]
    pub struct Native3dmGroup {
        pub id: ArchiveUuid,
        pub index: i32,
        pub name: String,
    }
    #[derive(Debug, Clone, PartialEq, serde::Serialize)]
    pub struct Native3dmMaterial {
        pub id: ArchiveUuid,
        pub index: i32,
        pub name: String,
        pub plugin_id: ArchiveUuid,
        /// Raw ON_Color bytes: RGB followed by transparency (zero is opaque).
        pub ambient: [u8; 4],
        pub diffuse: [u8; 4],
        pub emission: [u8; 4],
        pub specular: [u8; 4],
        pub reflection: [u8; 4],
        pub transparent: [u8; 4],
        pub ior: f64,
        pub reflectivity: f64,
        pub shine: f64,
        pub transparency: f64,
        pub shareable: bool,
        pub disable_lighting: bool,
        pub fresnel: bool,
        pub reflection_glossiness: f64,
        pub refraction_glossiness: f64,
        pub fresnel_ior: f64,
        pub render_material_id: ArchiveUuid,
        pub use_texture_alpha: bool,
    }
    #[derive(Debug, Clone, PartialEq, serde::Serialize)]
    pub struct Native3dmBlock {
        pub id: ArchiveUuid,
        pub index: i32,
        pub name: String,
        pub description: String,
        pub url: String,
        pub url_tag: String,
        pub units: u32,
        pub metres_per_unit: f64,
        pub custom_unit_name: String,
        /// The archived bounding-box cache, including native unset sentinels. Not authoritative geometry.
        pub archive_bounds: [f64; 6],
        pub members: Vec<ArchiveUuid>,
    }
    #[derive(Debug, Clone, PartialEq, serde::Serialize)]
    pub struct Native3dmInstance {
        pub definition_id: ArchiveUuid,
        /// Original affine matrix, before converting its translation into metres.
        pub archive_transform: [[f64; 4]; 4],
        /// Row-major affine mapping between kernel metre coordinate systems.
        pub transform: [[f64; 4]; 4],
        pub archive_bounds: [f64; 6],
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
    pub enum Native3dmMaterialSource {
        #[default]
        Layer,
        Object,
        Parent,
    }
    #[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
    pub struct Native3dmAttributes {
        pub name: String,
        pub material_index: Option<i32>,
        pub material_source: Native3dmMaterialSource,
        /// Native ON::object_mode value: 0 normal, 1 hidden, 2 locked, 3 definition member.
        pub mode: u8,
        pub group_indices: Vec<i32>,
    }
    #[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
    pub struct Native3dmMetadata {
        pub materials: Vec<Native3dmMaterial>,
        pub groups: Vec<Native3dmGroup>,
        pub blocks: Vec<Native3dmBlock>,
    }
    fn flag(p: &mut Read<'_>) -> R<bool> {
        match p.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(bad("invalid boolean")),
        }
    }
    fn ver(p: &mut Read<'_>) -> R<()> {
        if p.u32()? == 1 && p.u32()? == 0 {
            Ok(())
        } else {
            Err(unsupported("metadata chunk version"))
        }
    }
    fn nonnil(p: &mut Read<'_>) -> R<ArchiveUuid> {
        let id = p.bytes()?;
        if id == NIL {
            Err(bad("missing component id"))
        } else {
            Ok(id)
        }
    }
    fn index(p: &mut Read<'_>) -> R<i32> {
        let n = p.i32()?;
        if n < 0 {
            Err(bad("negative component index"))
        } else {
            Ok(n)
        }
    }
    fn string(p: &mut Read<'_>) -> R<String> {
        let n = p.u32()? as usize;
        if n == 0 {
            return Ok(String::new());
        }
        if n > 65536 {
            return Err(unsupported("metadata name exceeds limit"));
        }
        let raw = p.take(n * 2)?;
        let units: Vec<u16> = raw
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes([v[0], v[1]]))
            .collect();
        if units.last() != Some(&0) || units[..n - 1].contains(&0) {
            return Err(bad("metadata string terminator"));
        }
        String::from_utf16(&units[..n - 1]).map_err(|_| bad("invalid metadata text"))
    }
    fn bounds(p: &mut Read<'_>) -> R<[f64; 6]> {
        let mut q = [0.; 6];
        for x in &mut q {
            *x = p.f64()?
        }
        Ok(q)
    }
    fn wrapped<'a>(record: Chunk<'a>, uuid: ArchiveUuid) -> R<Chunk<'a>> {
        record.check(&[])?;
        let mut r = Read(record.data);
        let (id, data) = class(r.expect(CLASS)?)?;
        r.done()?;
        if id != uuid {
            return Err(unsupported("unexpected metadata class"));
        }
        Ok(data)
    }
    fn one_nested<'a>(d: Chunk<'a>) -> R<Chunk<'a>> {
        let mut a = Read(d.data);
        let child = a.expect(ANON)?;
        a.done()?;
        d.check(&[])?;
        Ok(child)
    }
    fn group(c: Chunk<'_>) -> R<Native3dmGroup> {
        let d = wrapped(c, GROUP)?;
        d.check(&[d.data])?;
        let mut p = Read(d.data);
        if p.byte()? != 0x11 {
            return Err(unsupported("group wire version"));
        }
        let index = index(&mut p)?;
        let name = string(&mut p)?;
        let id = nonnil(&mut p)?;
        p.done()?;
        Ok(Native3dmGroup { id, index, name })
    }
    fn material(c: Chunk<'_>) -> R<Native3dmMaterial> {
        let payload = wrapped(c, MATERIAL)?;
        if payload.data.first() == Some(&0x20) {
            return Err(unsupported("legacy material encoding"));
        }
        let d = one_nested(payload)?;
        let mut p = Read(d.data);
        ver(&mut p)?;
        let identity = p.expect(ANON)?;
        identity.check(&[identity.data])?;
        let mut ident = Read(identity.data);
        ver(&mut ident)?;
        let mask = ident.u32()?;
        if mask != 5 && mask != 13 {
            return Err(unsupported("material identity layout"));
        }
        let id = nonnil(&mut ident)?;
        let index = index(&mut ident)?;
        let name = if mask & 8 != 0 {
            string(&mut ident)?
        } else {
            String::new()
        };
        ident.done()?;
        let start = p.0;
        let plugin_id = p.bytes()?;
        let ambient = p.bytes()?;
        let diffuse = p.bytes()?;
        let emission = p.bytes()?;
        let specular = p.bytes()?;
        let reflection = p.bytes()?;
        let transparent = p.bytes()?;
        let ior = p.f64()?;
        let reflectivity = p.f64()?;
        let shine = p.f64()?;
        let transparency = p.f64()?;
        let pretex = &start[..start.len() - p.0.len()];
        let textures = p.expect(ANON)?;
        let mut t = Read(textures.data);
        ver(&mut t)?;
        if t.u32()? != 0 {
            return Err(unsupported("textured material"));
        }
        t.done()?;
        textures.check(&[textures.data])?;
        let tail = p.0;
        if p.u32()? != 0 {
            return Err(unsupported("material channel mappings"));
        }
        let shareable = flag(&mut p)?;
        let disable_lighting = flag(&mut p)?;
        let fresnel = flag(&mut p)?;
        let reflection_glossiness = p.f64()?;
        let refraction_glossiness = p.f64()?;
        let fresnel_ior = p.f64()?;
        let render_material_id = p.bytes()?;
        let use_texture_alpha = flag(&mut p)?;
        if render_material_id != NIL || plugin_id != NIL {
            return Err(unsupported("external render material"));
        }
        p.done()?;
        d.check(&[&d.data[..8], pretex, tail])?;
        Ok(Native3dmMaterial {
            id,
            index,
            name,
            plugin_id,
            ambient,
            diffuse,
            emission,
            specular,
            reflection,
            transparent,
            ior,
            reflectivity,
            shine,
            transparency,
            shareable,
            disable_lighting,
            fresnel,
            reflection_glossiness,
            refraction_glossiness,
            fresnel_ior,
            render_material_id,
            use_texture_alpha,
        })
    }
    fn block(c: Chunk<'_>) -> R<Native3dmBlock> {
        let payload = wrapped(c, DEFINITION)?;
        if payload.data.first().is_some_and(|b| *b >> 4 == 1) {
            return Err(unsupported("legacy block definition encoding"));
        }
        let d = one_nested(payload)?;
        let mut p = Read(d.data);
        ver(&mut p)?;
        let idc = p.expect(0x40008002)?;
        idc.check(&[idc.data])?;
        let mut i = Read(idc.data);
        ver(&mut i)?;
        if i.byte()? != 0 || i.byte()? != 1 {
            return Err(unsupported("definition component attributes"));
        }
        let id = nonnil(&mut i)?;
        if i.byte()? != 0 || i.byte()? != 1 {
            return Err(unsupported("definition component index"));
        }
        let index = index(&mut i)?;
        if i.byte()? != 1 {
            return Err(unsupported("unnamed block definition"));
        }
        let name = string(&mut i)?;
        i.done()?;
        let type_start = p.0;
        if p.u32()? != 1 {
            return Err(unsupported("non-static or linked instance definition"));
        }
        let unit = p.expect(ANON)?;
        unit.check(&[unit.data])?;
        let mut u = Read(unit.data);
        ver(&mut u)?;
        let units = u.u32()?;
        let metres_per_unit = u.f64()?;
        let custom_unit_name = string(&mut u)?;
        u.done()?;
        if metres_per_unit <= 0. || units > 25 {
            return Err(bad("invalid definition unit system"));
        }
        let tail = p.0;
        let description = string(&mut p)?;
        let url = string(&mut p)?;
        let url_tag = string(&mut p)?;
        let archive_bounds = bounds(&mut p)?;
        if !flag(&mut p)? {
            return Err(unsupported("external definition geometry"));
        }
        let n = p.u32()? as usize;
        if n == 0 || n > 1_000_000 || n > p.0.len() / 16 {
            return Err(bad("definition member length"));
        }
        let mut members = Vec::with_capacity(n);
        let mut seen = BTreeSet::new();
        for _ in 0..n {
            let id = nonnil(&mut p)?;
            if !seen.insert(id) {
                return Err(bad("duplicate definition member"));
            }
            members.push(id)
        }
        if flag(&mut p)? {
            return Err(unsupported("external definition dependency"));
        }
        p.done()?;
        d.check(&[&d.data[..8], &type_start[..4], tail])?;
        Ok(Native3dmBlock {
            id,
            index,
            name,
            description,
            url,
            url_tag,
            units,
            metres_per_unit,
            custom_unit_name,
            archive_bounds,
            members,
        })
    }
    pub(super) fn instance(d: Chunk<'_>, scale: f64) -> R<Native3dmInstance> {
        d.check(&[d.data])?;
        let mut p = Read(d.data);
        if p.byte()? != 0x10 {
            return Err(unsupported("instance reference version"));
        }
        let definition_id = nonnil(&mut p)?;
        let mut transform = [[0.; 4]; 4];
        for row in &mut transform {
            for v in row {
                *v = p.f64()?
            }
        }
        if transform[3] != [0., 0., 0., 1.] {
            return Err(unsupported("projective instance transform"));
        }
        // Admit only provably invertible affine transforms. Cancellation, overflow and
        // underflow exit explicitly; never bake an uncertain occurrence into geometry.
        let archive_transform = transform;
        // Keep the determinant forward-error bound applicable even for highly
        // non-uniform matrices. A tiny pair that rounds to zero could otherwise
        // be multiplied by a large third value and mask exact cancellation.
        let triple = |u: f64, v: f64, w: f64| -> R<f64> {
            if u == 0. || v == 0. || w == 0. {
                return Ok(0.);
            }
            let uv = u * v;
            let product = uv * w;
            if !uv.is_normal() || !product.is_normal() {
                return Err(unsupported("uncertifiable instance determinant"));
            }
            Ok(product)
        };
        let [a, b, c, _] = transform;
        let terms = [
            triple(a[0], b[1], c[2])?,
            triple(a[1], b[2], c[0])?,
            triple(a[2], b[0], c[1])?,
            -triple(a[0], b[2], c[1])?,
            -triple(a[1], b[0], c[2])?,
            -triple(a[2], b[1], c[0])?,
        ];
        let sum: f64 = terms.iter().copied().sum();
        let magnitude: f64 = terms.iter().map(|v| v.abs()).sum();
        if !magnitude.is_finite()
            || sum.abs() <= 16. * f64::EPSILON * magnitude
            || magnitude < f64::MIN_POSITIVE
        {
            return Err(unsupported("singular or uncertifiable instance transform"));
        }
        for row in &mut transform[..3] {
            let t = row[3] * scale;
            if !t.is_finite() || (row[3] != 0. && t == 0.) {
                return Err(bad("instance translation conversion overflow/underflow"));
            }
            row[3] = t
        }
        let archive_bounds = bounds(&mut p)?;
        p.done()?;
        Ok(Native3dmInstance {
            definition_id,
            archive_transform,
            transform,
            archive_bounds,
        })
    }
    pub(super) fn attributes(p: &mut Read<'_>) -> R<Native3dmAttributes> {
        let mut a = Native3dmAttributes::default();
        let mut prev = 0;
        loop {
            let k = p.byte()?;
            if k == 0 {
                break;
            }
            if k <= prev {
                return Err(bad("repeated/unordered object attribute"));
            }
            prev = k;
            match k {
                1 => a.name = string(p)?,
                4 => a.material_index = Some(index(p)?),
                12 => {
                    a.mode = p.byte()?;
                    if a.mode > 3 {
                        return Err(unsupported("object mode"));
                    }
                }
                16 => {
                    a.material_source = match p.byte()? {
                        0 => Native3dmMaterialSource::Layer,
                        1 => Native3dmMaterialSource::Object,
                        3 => Native3dmMaterialSource::Parent,
                        _ => return Err(unsupported("object material source")),
                    }
                }
                18 => {
                    let n = p.u32()? as usize;
                    if n > 1_000_000 || n > p.0.len() / 4 {
                        return Err(bad("group list length"));
                    }
                    let mut seen = BTreeSet::new();
                    for _ in 0..n {
                        let i = index(p)?;
                        if !seen.insert(i) {
                            return Err(bad("duplicate group assignment"));
                        }
                        a.group_indices.push(i)
                    }
                }
                _ => return Err(unsupported("unhandled object attribute tag")),
            }
        }
        Ok(a)
    }
    pub(super) fn read_table(c: Chunk<'_>, m: &mut Native3dmMetadata) -> R<()> {
        let mut t = Read(c.data);
        loop {
            let n = t.chunk()?;
            if n.tag == TABLE_END {
                if n.value != 0 {
                    return Err(bad("invalid metadata table end"));
                }
                return t.done();
            }
            match (c.tag, n.tag) {
                (0x10000010, 0x20008040) => m.materials.push(material(n)?),
                (0x10000018, 0x20008073) => m.groups.push(group(n)?),
                (0x10000021, 0x20008076) => m.blocks.push(block(n)?),
                _ => return Err(unsupported("unknown metadata table entry")),
            }
        }
    }
    pub(super) fn validate(
        m: &Native3dmMetadata,
        layers: &[Native3dmLayer],
        objects: &[Native3dmObject],
        ids: &mut BTreeSet<ArchiveUuid>,
    ) -> R<()> {
        let mut materials = BTreeSet::new();
        let mut groups = BTreeSet::new();
        let mut block_ids = BTreeSet::new();
        let mut block_indices = BTreeSet::new();
        for x in &m.materials {
            if !materials.insert(x.index) || !ids.insert(x.id) {
                return Err(bad("duplicate material identity"));
            }
        }
        for x in &m.groups {
            if !groups.insert(x.index) || !ids.insert(x.id) {
                return Err(bad("duplicate group identity"));
            }
        }
        for b in &m.blocks {
            if !block_ids.insert(b.id) || !ids.insert(b.id) || !block_indices.insert(b.index) {
                return Err(bad("duplicate block identity"));
            }
        }
        for l in layers {
            if l.material_index.is_some_and(|i| !materials.contains(&i)) {
                return Err(bad("unknown layer material"));
            }
        }
        let by_id: BTreeMap<_, _> = objects.iter().map(|o| (o.id, o)).collect();
        let mut owned = BTreeSet::new();
        let mut dependencies = BTreeMap::<ArchiveUuid, BTreeSet<ArchiveUuid>>::new();
        let mut parents = BTreeMap::<ArchiveUuid, Vec<ArchiveUuid>>::new();
        for b in &m.blocks {
            let mut dep = BTreeSet::new();
            for id in &b.members {
                let obj = by_id
                    .get(id)
                    .ok_or_else(|| bad("missing definition member"))?;
                if obj.attributes.mode != 3 || !owned.insert(*id) {
                    return Err(bad("invalid or multiply owned definition member"));
                }
                if let Native3dmGeometry::Instance(i) = &obj.geometry {
                    if dep.insert(i.definition_id) {
                        parents.entry(i.definition_id).or_default().push(b.id)
                    }
                }
            }
            dependencies.insert(b.id, dep);
        }
        for o in objects {
            let a = &o.attributes;
            if (a.mode == 3) != owned.contains(&o.id) {
                return Err(bad("unowned definition object"));
            }
            if a.material_index.is_some_and(|i| !materials.contains(&i))
                || a.group_indices.iter().any(|g| !groups.contains(g))
            {
                return Err(bad("unknown object material/group"));
            }
            if let Native3dmGeometry::Instance(i) = &o.geometry {
                if !block_ids.contains(&i.definition_id) {
                    return Err(bad("unknown instance definition"));
                }
            }
        }
        let mut ready: Vec<_> = dependencies
            .iter()
            .filter_map(|(k, v)| v.is_empty().then_some(*k))
            .collect();
        let mut resolved = 0;
        while let Some(k) = ready.pop() {
            resolved += 1;
            if let Some(pp) = parents.get(&k) {
                for parent in pp {
                    let d = dependencies
                        .get_mut(parent)
                        .ok_or_else(|| bad("invalid block graph"))?;
                    d.remove(&k);
                    if d.is_empty() {
                        ready.push(*parent)
                    }
                }
            }
        }
        if resolved != m.blocks.len() {
            return Err(bad("cyclic block graph"));
        }
        Ok(())
    }
