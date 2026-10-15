$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
$env:CARGO_BUILD_JOBS = "2"
$env:CARGOQ_TIMEOUT = "10800"
$env:CARGO_TARGET_DIR = "C:\Users\stefa\look\loop\target-shared"
Set-Location C:\Users\stefa\look
$LOG = "C:\Users\stefa\look\loop\rz10b_landing_checks.log"
$VERDICT = "C:\Users\stefa\look\loop\rz10b_landing_verdict.txt"
Remove-Item $VERDICT -ErrorAction SilentlyContinue
function Log($m) { Add-Content -LiteralPath $LOG -Value ("[{0}] {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
$fail = 0
Log "landing checks for merge RZ-10b (worker 09a44191; D4 refusal kinds) begin"
foreach ($job in @(
    @{ name = "fmt";       cmd = "cargo fmt --all -- --check" },
    @{ name = "checkepi";  cmd = "cargo check -p truck-epistemics --locked --all-targets" },
    @{ name = "check123d"; cmd = "cargo check -p truck123d --locked --all-targets" },
    @{ name = "testepi";   cmd = "cargo test -p truck-epistemics --locked --lib" }
)) {
    Log ("START " + $job.name + ": " + $job.cmd)
    $out = Invoke-Expression ($job.cmd + " 2>&1") | Out-String
    $code = $LASTEXITCODE
    Log ("DONE " + $job.name + " exit=" + $code)
    if ($code -ne 0) { $fail = 1; $out | Add-Content -LiteralPath ($LOG + ".fail") }
}
Log ("landing checks complete fail=" + $fail)
Set-Content -LiteralPath $VERDICT -Value ("FAIL=" + $fail)
