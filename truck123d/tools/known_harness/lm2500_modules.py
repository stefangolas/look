import os, sys, traceback, time, json
sys.path[:0] = [os.environ["PYEXT"], "corpus/ttc", "corpus/ttc/trees/gas_turbine/src"]
import door
door.ENGINE = "truck"; door.install_truck_alias()
from lib.lm2500 import casing, combustor, compressor, drives, frames, turbines
MODULES = {
    "compressor_rotor": compressor.compressor_rotor,
    "compressor_blades": lambda: [compressor.blade_row(k)[0] for k in range(1, 17)],
    "stators": compressor.stators, "casing": casing.casing, "inlet": frames.inlet,
    "front_frame": frames.front_frame, "rear_frame": frames.rear_frame, "combustor": combustor.combustor,
    "hp_turbine": turbines.hp_turbine, "mid_frame": frames.mid_frame, "power_turbine": turbines.power_turbine,
    "turbine_rear_frame": frames.turbine_rear_frame, "transfer_gearbox": drives.transfer_gearbox,
    "accessories": drives.accessories, "coupling": drives.coupling, "mounts": frames.mounts,
}
name = sys.argv[1]
t0 = time.time()
def where(e):
    tb = traceback.extract_tb(e.__traceback__)
    return " <- ".join([f"{os.path.basename(f.filename)}:{f.lineno}" for f in tb if "lm2500" in f.filename][-3:])
try:
    parts = MODULES[name]()
except Exception as e:
    print(json.dumps(dict(module=name, stage="model", at=where(e), s=round(time.time() - t0, 1), error=str(e)[:240])), flush=True); sys.exit()
bad = []
for k, p in enumerate(parts):
    try:
        p.volume
    except Exception as e:
        bad.append(dict(part=getattr(p, "label", str(k)), at=where(e), error=str(e)[:200]))
print(json.dumps(dict(module=name, parts=len(parts), failed=len(bad), s=round(time.time() - t0, 1), first=bad[:3])), flush=True)
