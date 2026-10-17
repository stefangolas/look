#![deny(clippy::unwrap_used)]

//! RZ-40a: the analytic carrier (lines, circles/arcs, conics).
//!
//! RZ-40-shim freezes the [`Carrier`] contract and leaves this file as an
//! honest walking skeleton: every operation is a typed
//! `NotBuilt { link: "R2-contact" }` refusal, never an approximation. RZ-40a
//! fills these bodies; its write set is exactly this file.

use truck_epistemics::realize::Cause;

use super::{
    not_built, Carrier, CarrierFamily, CarrierJet, ClaimVerdict, FaceIncidencePair, FaceParam,
    FaceRef, IntersectionCover, LeafSolid, CARRIER_LINK,
};

/// The analytic carrier skeleton (RZ-40a owns the impl body).
#[derive(Clone, Copy, Debug, Default)]
pub struct AnalyticCarrier;

impl Carrier for AnalyticCarrier {
    fn eval(
        &self,
        _leaf: &LeafSolid,
        _face: FaceRef,
        _param: FaceParam,
    ) -> Result<[f64; 3], Cause> {
        Err(not_built(CARRIER_LINK))
    }

    fn jet(
        &self,
        _leaf: &LeafSolid,
        _face: FaceRef,
        _param: FaceParam,
    ) -> Result<CarrierJet, Cause> {
        Err(not_built(CARRIER_LINK))
    }

    fn enclose(
        &self,
        _leaf: &LeafSolid,
        _face: FaceRef,
        _domain: [FaceParam; 2],
    ) -> Result<[[f64; 3]; 2], Cause> {
        Err(not_built(CARRIER_LINK))
    }

    fn invert(
        &self,
        _leaves: &[LeafSolid],
        _pair: FaceIncidencePair,
        _cover: &IntersectionCover,
    ) -> ClaimVerdict {
        ClaimVerdict::Uncertifiable(not_built(CARRIER_LINK))
    }

    fn class(&self) -> CarrierFamily {
        CarrierFamily::Analytic
    }
}
