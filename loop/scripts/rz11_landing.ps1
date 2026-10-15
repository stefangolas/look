$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
$env:CARGO_BUILD_JOBS = "2"
$env:CARGOQ_TIMEOUT = "10800"
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
Set-Location C:\Users\stefa\look
$LOG = "C:\Users\stefa\look\loop\rz11_landing_checks.log"
$VERDICT = "C:\Users\stefa\look\loop\rz11_landing_verdict.txt"
Remove-Item $VERDICT -ErrorAction SilentlyContinue
function Log($m) { Add-Content -LiteralPath $LOG -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
$fail = 0
Log "landing checks for merge RZ-11 (worker 65d0cd2c via transactional flow) begin"
foreach ($job in @(
    @{ name = "fmt";        cmd = "cargo fmt --all -- --check" },
    @{ name = "checkshape"; cmd = "cargo check -p truck-shapeops --locked --all-targets" },
    @{ name = "check123d";  cmd = "cargo check -p truck123d --locked --all-targets" },
    @{ name = "libtests";   cmd = "cargo test -p truck-shapeops --locked --lib boolfn; cargo test -p truck123d --locked --lib csg" },
    @{ name = "map";        cmd = "python loop\assembly\check.py realize" }
)) {
    Log ("START " + $job.name + ": " + $job.cmd)
    $out = Invoke-Expression ($job.cmd + " 2>&1") | Out-String
    $code = $LASTEXITCODE
    Log ("DONE " + $job.name + " exit=" + $code)
    if ($code -ne 0) { $fail = 1; $out | Add-Content -LiteralPath ($LOG + ".fail") }
}
Log ("landing checks complete fail=" + $fail)
Set-Content -LiteralPath $VERDICT -Value ("FAIL=" + $fail)
