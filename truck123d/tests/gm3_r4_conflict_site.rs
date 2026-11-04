//! GM-3: the R4 conflict site and slit-chain measurement on the real cut.
//!
//! **Removed (TST-1, 2026-11-03).** This suite's L1-L5 measurement on the real
//! `mono_skin - mono_cavity` cut is superseded by GM-4's deterministic cover
//! dump (`gm4_cover_dump`, measurement tier) and the M4 witness, which carry
//! the same conflict-site evidence in a checked document. The former
//! `the_real_mono_cut_has_a_measurable_r4_conflict_site` test function is
//! deleted rather than ignored: keeping a second, slower copy of the dump
//! would lose no coverage. The GM-3 document itself remains at
//! `loop/geomap/f1__monocoque/gm3.json`.
//!
//! ```console
//! cargo test --profile quick -p truck123d --test gm3_r4_conflict_site
//! ```
