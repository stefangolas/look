# Upstream text-to-cad probe (session 2ak)

Runs upstream `earthtojake/text-to-cad` part scripts through `corpus/ttc/door.py`
on the realize path, with a `truck123d.pyd` built from this tree.

Setup: `git clone --depth 1 https://github.com/earthtojake/text-to-cad.git <dir>`;
build `cargo build --profile quick --locked -j 1 -p truck123d --lib` and copy
`target/session_fast/quick/truck123d.dll` to `<pyd_dir>/truck123d.pyd`.

- `ttc_probe.py <door_dir> <part.py>`: one part, one JSON line (ok, volume,
  faces, error, first non-door frame). Stubs `cad`, `bd_materials`,
  `threejs_materials` with a permissive import finder and sets
  `sys.modules["build123d"]` to the door module.
- `ttc_drive.py <pyd_dir> <timeout_s> <out.jsonl> <part.py>...`: one process
  per part; `show.py <out.jsonl>` prints the rows.
- `m0_baseline.py <pyd_dir> <out.json> <part.py>...`: per-row M0 counters from
  the last `G-WIT` line.
- `tray_repro.py`, `corner_repro.py`: flush-face known answers (door level).
- `offset_door.py`, `offset_door2.py`: M1 offsets through door vs. authored
  equivalents and closed forms.

Upstream scripts are executed code; run them only from a fresh clone.
Paths to the door/worktree are hardcoded to `loop/slots/10/wt`.
