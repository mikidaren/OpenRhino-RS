//! Writer-only topology plan for one pair of proved rectangular box shells.
use super::*;

const TOL: f64 = 1e-9;
const BOX_ERROR: &str = "STEP sealed void requires exact rectangular outer and cavity shells";

pub(super) struct WriterPlan {
    outward: BrepBodyV2,
    outer: usize,
    cavity: usize,
}

/// Preserve the STEP caller's bounded-profile diagnostic. The native proof
/// itself does not depend on the STEP reader or writer.
pub(super) fn certify_native_box_void(body: &BrepBodyV2) -> R<(usize, usize)> {
    let proof = super::super::validate::sealed_cardinal_box_void(body, TOL)
        .ok_or_else(|| err(BOX_ERROR))??;
    super::super::validate::validate(body, TOL)?;
    Ok(proof.roles())
}

impl WriterPlan {
    /// Complete the scope and orientation plan before creating STEP entities.
    pub(super) fn prepare(body: &BrepBodyV2) -> R<Self> {
        let roles = certify_native_box_void(body)?;
        Self::from_certified_body(body, roles)
    }

    pub(super) fn prepare_nested_prism(body: &BrepBodyV2) -> R<Self> {
        let (outer, cavity) = nested_line_prism_void::certify_native(body)?;
        let mut outward = body.clone();
        void_orientation::orient_nested_prism_void(&mut outward, &body.shells[cavity].id)?;
        Ok(Self {
            outward,
            outer,
            cavity,
        })
    }

    /// Shared outward emission view; the caller must prove the native profile.
    pub(super) fn from_certified_body(body: &BrepBodyV2, roles: (usize, usize)) -> R<Self> {
        let mut outward = body.clone();
        void_orientation::orient_planar_void(
            &mut outward,
            &body.shells[roles.1].id,
            convex_void::candidate(body),
        )?;
        Ok(Self {
            outward,
            outer: roles.0,
            cavity: roles.1,
        })
    }

    pub(super) fn body(&self) -> &BrepBodyV2 {
        &self.outward
    }

    pub(super) fn outer(&self) -> &Shell {
        &self.outward.shells[self.outer]
    }

    pub(super) fn emit<'a>(&'a self, w: &mut Writer, fs: &HashMap<&'a FaceId, u64>) -> R<u64> {
        let mut base = [0; 2];
        // The reader uses the base entity numbers to reproduce array order;
        // the solid references, never this iteration order, determine roles.
        for (i, shell) in self.outward.shells.iter().enumerate() {
            let faces = shell
                .faces
                .iter()
                .map(|f| lookup(fs, f))
                .collect::<R<Vec<_>>>()?;
            base[i] = w.put(format!(
                "CLOSED_SHELL({},({}))",
                label(&shell.id.0)?,
                refs(&faces)
            ));
        }
        // This wrapper has no separate native persistent ID.
        let wrapper = w.put(format!(
            "ORIENTED_CLOSED_SHELL('',*,#{},.F.)",
            base[self.cavity]
        ));
        Ok(w.put(format!(
            "BREP_WITH_VOIDS({},#{},(#{wrapper}))",
            label(&self.outward.id.0)?,
            base[self.outer],
        )))
    }
}
