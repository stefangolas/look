"""GM-2B: run the unchanged GM-4 scripts M1, M4 and M6 on one row dump.

    python loop/geomap/gm2_run_gm4.py --row f1/monocoque

The scripts themselves are untouched: this runner only re-points their
`load_dump` and `write_section` destinations at the row's `gm4/2` dump and
`loop/geomap/<row>/gm4.json`. A row that stopped before R3 yields empty
populations, never fabricated zeros in the geometry map.
"""

from __future__ import annotations

import gzip
import importlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
GM4 = HERE / "gm4"
sys.path.insert(0, str(GM4))

import common  # noqa: E402


def load_dump(path=None):
    with gzip.open(common.DUMP, "rt", encoding="utf-8") as handle:
        return json.load(handle)


def main(argv: list[str]) -> int:
    if "--row" not in argv:
        print(__doc__)
        return 2
    row = argv[argv.index("--row") + 1]
    row_dir = row.replace("/", "__")
    common.DUMP = str(HERE / "cache" / row_dir / "gm2b_dump.json.gz")
    common.OUTPUT = str(HERE / row_dir / "gm4.json")
    if not Path(common.DUMP).exists():
        print(f"GM-2B skip {row}: no dump")
        return 0
    common.load_dump = load_dump
    status = {}
    for name in ("m1_slit_discriminator", "m4_conflict_witness", "m6_transversality"):
        module = importlib.import_module(name)
        module.load_dump = load_dump
        try:
            module.measure()
            status[name] = {"ran": True}
        except Exception as error:  # noqa: BLE001 - the unchanged script's refusal is the record
            status[name] = {"ran": False, "error": f"{type(error).__name__}: {error}"}
            print(f"GM-2B {row} {name}: {status[name]['error']}")
    destination = Path(common.OUTPUT)
    destination.parent.mkdir(parents=True, exist_ok=True)
    ledger = destination.parent / "gm2_scripts.json"
    ledger.write_text(json.dumps({"row": row, "scripts": status}, indent=1) + "\n", encoding="utf-8")
    print(f"GM-2B GM-4 scripts wrote {common.OUTPUT} ({ledger.name})")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
