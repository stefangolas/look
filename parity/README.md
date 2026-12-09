# look Bathos 0.20.0 Parity Declarations & Adapter

This directory contains the `bathos 0.20.0` Schema `1.0.0` Ring 2 parity setup for the `look` CAD kernel (`truck123d`), separated strictly into external reference parity and in-house differential/metamorphic optimization parity.

## Files

- `look_external_ref.parity.bth.toml` (**Manifest A**): Confirmatory external parity against closed-form analytic solutions (`published_values` + authoritative `sealed_dump` + `functional_spec`) over `facts_continuous` (`8 x float64`, `rtol = 1e-6, atol = 1e-9`) and `facts_topology` (`12 x int64`, bitwise, excluding `revision`), plus `refused_by_design` waivers on unimplemented CAD verbs.
- `look_external_ref.discrepancies.bth.toml`: G21 discrepancy register separated cleanly from `[[waiver]]` `refused_by_design` entries.
- `look_metamorphic_opt.parity.bth.toml` (**Manifest B**): In-house differential and metamorphic consistency against `own_prior_version` (`a93dc64a` / `ee26aafb`) at `rtol = 1e-12, atol = 1e-12` (`far`, `far_rot`, `"equals"`, `"ie"`, `"sub_ie"`). Note: Manifest B cannot substitute for Manifest A (`MC-1`).
- `look_bathos_adapter.py`: Wraps `truck123d.bd_realize_facts` with strict `exact_available == True` enforcement (`RefusalFacetedFallback` against faceted fallback), `CompareCallSession`, `write_cell_evidence` (`RawArray`/`StringArray`), `exit_shim` code keys, non-JAX Stage-0 `ProbeRecord` construction, Ring 2 store seeding, and runnable `MC-1..MC-4` negative controls.
- `registry/`: Static Ring 2 `RegistrySnapshot` (`surface.json`, `alias_map.json`, `axes.json`, `snapshot.json`).
- `sealed_dump/`: Deterministic `sealed_dump.v1` JSON + `.npz` bundles for Manifest A and Manifest B.
- `tests/test_parity_adapter.py`: Offline validation, G21 discrepancy/waiver checks, `ProbeRecord` contract, and `MC-1..MC-4` negative-control tests.

## Authoritative Verification (on `titanix` against `--release` `truck123d.so`)

```bash
bth parity validate parity/look_external_ref.parity.bth.toml
bth parity validate parity/look_metamorphic_opt.parity.bth.toml

python parity/look_bathos_adapter.py grade \
  --manifest parity/look_external_ref.parity.bth.toml \
  --parity-dir parity \
  --parity-store /tmp/look_parity_store \
  --catalog-dir /tmp/look_catalog \
  --ext /path/to/target/release/truck123d.so

python parity/look_bathos_adapter.py grade \
  --manifest parity/look_metamorphic_opt.parity.bth.toml \
  --parity-dir parity \
  --parity-store /tmp/look_parity_store \
  --catalog-dir /tmp/look_catalog \
  --ext /path/to/target/release/truck123d.so

python parity/look_bathos_adapter.py negative-controls \
  --parity-dir parity \
  --ext /path/to/target/release/truck123d.so
```
