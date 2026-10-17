#![deny(clippy::unwrap_used)]

//! RZ-40b: the B-spline + rational carrier.
//!
//! RZ-40-shim freezes the [`Carrier`] contract and leaves this file as an
//! honest walking skeleton: every operation is a typed
//! `NotBuilt { link: "R2-contact" }` refusal, never an approximation. RZ-40b
//! fills these bodies (and the H1 typed refusal at the tracer call site); its
//! write set includes this file.

use truck_epistemics::realize::Cause;

use super::{
    not_built, Carrier, CarrierFamily, CarrierJet, ClaimVerdict, FaceIncidencePair, FaceParam,
    FaceRef, IntersectionCover, LeafSolid, CARRIER_LINK,
};

/// The B-spline / rational carrier skeleton (RZ-40b owns the impl body).
#[derive(Clone, Copy, Debug, Default)]
pub struct BSplineCarrier;

impl Carrier for BSplineCarrier {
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
        CarrierFamily::BSpline
    }
}
