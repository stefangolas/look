$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
Set-Location C:\Users\stefa\look
# BO-070 section-4 (L-mono-outcome, target 5): the real monocoque row through
# the door at merged HEAD accd0d55 (BO-070 emit realization landed). The
# pre-registered table governs: ceiling 120, 2 runs, determinism, stackdump
# armed; the release pyd is built by the driver (the tree changed since
# BC-090's staged pyd, so no --skip-build). Volume is reported, never gating.
python loop\scripts\census_row_driver.py --row f1/monocoque `
    --out loop\results\BO-070-RUN1.json --id BO-070-RUN1 `
    --ceiling 120 --runs 2 *> loop\bo070_census_run1.log
$code = $LASTEXITCODE
Add-Content -Path loop\bo070_census_run1.log -Value "driver-exit=$code"
