"""Build each LM2500 module alone and report its time and invalid solids.

usage: python check_lm2500.py [MODULE ...]
Run from the repository root with corpus/ttc on PYTHONPATH. With no
arguments every module is built; the power turbine takes about two minutes.
"""
import json
import sys
import time
import traceback
from pathlib import Path

import door

door.install_cadgen_alias()
sys.path.insert(0, str(Path(__file__).resolve().parent / "src"))

from lib.lm2500 import casing, combustor, compressor, drives, frames, turbines  # noqa: E402

MODULES = {
    "compressor_rotor": compressor.compressor_rotor,
    "compressor_blades": lambda: [compressor.blade_row(k)[0] for k in range(1, 17)],
    "stators": compressor.stators,
    "casing": casing.casing,
    "inlet": frames.inlet,
    "front_frame": frames.front_frame,
    "rear_frame": frames.rear_frame,
    "combustor": combustor.combustor,
    "hp_turbine": turbines.hp_turbine,
    "mid_frame": frames.mid_frame,
    "power_turbine": turbines.power_turbine,
    "turbine_rear_frame": frames.turbine_rear_frame,
    "transfer_gearbox": drives.transfer_gearbox,
    "accessories": drives.accessories,
    "coupling": drives.coupling,
    "mounts": frames.mounts,
}


def main(names):
    unknown = [n for n in names if n not in MODULES]
    if unknown:
        print(json.dumps(dict(error="unknown module", names=unknown, known=list(MODULES))))
        return 2
    failed = False
    for name in names or MODULES:
        t0 = time.perf_counter()
        try:
            parts = MODULES[name]()
        except Exception as exc:
            traceback.print_exc(limit=4)
            print(json.dumps(dict(module=name, error=f"{type(exc).__name__}: {exc}")), flush=True)
            failed = True
            continue
        invalid = [p.label for p in parts if not p.is_valid]
        failed |= bool(invalid)
        print(json.dumps(dict(module=name, parts=len(parts), invalid=invalid,
                              build_s=round(time.perf_counter() - t0, 2))), flush=True)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
