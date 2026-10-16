$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
$env:CARGO_BUILD_JOBS = "2"
$env:CARGOQ_TIMEOUT = "10800"
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
Set-Location C:\Users\stefa\look
$LOG = "C:\Users\stefa\look\loop\wave2_landing_checks.log"
$VERDICT = "C:\Users\stefa\look\loop\wave2_landing_verdict.txt"
Remove-Item $VERDICT -ErrorAction SilentlyContinue
function Log($m) { Add-Content -LiteralPath $LOG -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
$fail = 0
Log "Wave-2 combined landing checks (RZ-20 404ab4c0 + RZ-21 901a35f9 + RZ-25 4a992f0d + RZ-32 6e44a5ea + RZ-22a fe4aa5a3) begin"
foreach ($job in @(
    @{ name = "fmt";       cmd = "cargo fmt --all -- --check" },
    @{ name = "check123d"; cmd = "cargo check -p truck123d --locked --all-targets" },
    @{ name = "checkepi";  cmd = "cargo check -p truck-epistemics --locked --all-targets" },
    @{ name = "csg";       cmd = "cargo test -p truck123d --locked --lib csg" },
    @{ name = "leaf";      cmd = "cargo test -p truck123d --locked --lib realize::leaf" },
    @{ name = "realize";   cmd = "cargo test -p truck123d --locked --test realize_oracle --test realize_laws --test rz12_skeleton --test rz21_namespaces" },
    @{ name = "suites";    cmd = "cargo test -p truck123d --locked --test bo070_ship_mono --test bo060_consumers --test bc076_wiring --test rz00_stitch_cause" },
    @{ name = "map";       cmd = "python loop\assembly\check.py --all" }
)) {
    Log ("START " + $job.name + ": " + $job.cmd)
    $out = Invoke-Expression ($job.cmd + " 2>&1") | Out-String
    $code = $LASTEXITCODE
    Log ("DONE " + $job.name + " exit=" + $code)
    if ($code -ne 0) { $fail = 1; $out | Add-Content -LiteralPath ($LOG + ".fail") }
}
Log ("landing checks complete fail=" + $fail)
Set-Content -LiteralPath $VERDICT -Value ("FAIL=" + $fail)
