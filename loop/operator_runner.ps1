# The loop operator runner: spawns a fresh operator agent every 20 minutes,
# kills it at 15 (the timeout), logs everything. Singleton-guarded.
#
# The operator is a CONTROL-FLOW agent per loop/OPERATOR_CHARTER.md.
# Model: glm-5.3-flash. If the provider 402s, the cycle logs it and the
# next cycle retries - balance is human-owned.

$ErrorActionPreference = 'Continue'
$env:PYTHONIOENCODING = 'utf-8'
$env:PATH = "C:\Users\stefa\look\loop\cargoq;C:\Users\stefa\AppData\Local\Python\pythoncore-3.14-64;C:\Program Files\PyManager\runtime;" + $env:PATH
Set-Location C:\Users\stefa\look

$LOG = "C:\Users\stefa\look\loop\operator2.log"

function Log([string]$msg) {
    $ts = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
    Add-Content -LiteralPath $LOG -Value "[$ts] $msg" -ErrorAction Continue
}

# Startup banner proves the runner is alive and writable
Log "RUNNER STARTED (pid $PID) - cycle every 20 min, agent timeout 15 min"

# Owner directive 2026-09-19: the runner is disabled while the wedge
# (revived instances never log a banner) is diagnosed. Remove the
# sentinel file to re-enable.
if (Test-Path "C:\Users\stefa\look\loop\OPERATOR_DISABLED") {
    Log "RUNNER DISABLED (OPERATOR_DISABLED present) - exiting"
    exit 0
}

$PIDFILE = "C:\Users\stefa\look\loop\operator_runner.pid"

while ($true) {
    try {
        # Singleton guard via PID file: skip only if a LIVE runner holds it
        $held = if (Test-Path $PIDFILE) { Get-Content $PIDFILE -ErrorAction SilentlyContinue } else { $null }
        if ($held -and ($held -ne "$PID") -and (Get-Process -Id $held -ErrorAction SilentlyContinue)) {
            Log "GUARD: runner pid $held alive - skipping cycle"
            Start-Sleep -Seconds 1200
            continue
        }
        Set-Content -LiteralPath $PIDFILE -Value "$PID"

        # OWNER DIRECTIVE 2026-09-14: the operator loop must not run while
        # a main (interactive) session is active. Its git hygiene reverted
        # the main session's uncommitted harness work once already (the
        # 21:32Z revert of the slot-ownership package) - two agents doing
        # git operations on one worktree is the failure mode. The main
        # session creates loop/MAIN_SESSION_ACTIVE and refreshes or deletes
        # it when done; a lock older than 4 h is a crashed session and the
        # operator proceeds.
        $MAINLOCK = "C:\Users\stefa\look\loop\MAIN_SESSION_ACTIVE"
        if (Test-Path $MAINLOCK) {
            $ageMin = ((Get-Date) - (Get-Item $MAINLOCK).LastWriteTime).TotalMinutes
            if ($ageMin -lt 240) {
                Log ("GUARD: main session active (lock {0:N0} min old) - infra health only, no agent cycle" -f $ageMin)
                # Infrastructure health is NEVER gated by the lock: a dead
                # cargoq during a main session stalls every worker silently
                # (paid 2026-09-14 ~22:00). Keep the substrate alive; do not
                # spawn the agent (no git operations, no landings).
                $ping = & curl.exe -s --max-time 5 http://127.0.0.1:8231/ping
                if (-not $ping -or $ping -notmatch '"ok"') {
                    Log "GUARD-INFRA: cargoq down - restarting"
                    Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = 'python C:\Users\stefa\look\loop\cargoq\server.py' } | Out-Null
                }
                $wdPid = Get-Content C:\Users\stefa\look\loop\watchdog.lock -ErrorAction SilentlyContinue
                if (-not ($wdPid -and (Get-Process -Id $wdPid -ErrorAction SilentlyContinue))) {
                    Log "GUARD-INFRA: watchdog dead - restarting"
                    Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = 'python C:\Users\stefa\look\loop\watchdog.py' } | Out-Null
                }
                Start-Sleep -Seconds 1200
                continue
            } else {
                Log ("GUARD: main-session lock stale ({0:N0} min) - treating as crashed, proceeding" -f $ageMin)
            }
        }

        Log "CYCLE START - spawning operator agent (deepseek-v4-flash, timeout 15 min)"

        # Spawn the agent via -EncodedCommand (no quoting issues): the child
        # reads the charter FROM FILE (the S2 packet-copy precedent - the
        # 2026-09-18 incident: inlining the charter text here hit the
        # 8191-char cmd-shim limit after the charter grew, and every
        # overnight cycle died with "The command line is too long" before
        # the agent started). NOTE: glm-5.3-flash's zai route 500s
        # ("Unexpected server error") - deepseek is the operator model.
        # 2026-09-19 FIX (the wedge): the child's `*>>` redirect writes
        # UTF-16LE while the runner's Add-Content writes ASCII - sharing
        # one log file mixed encodings and (a) broke the banner the
        # watchdog's staleness check depends on, (b) wedged Add-Content.
        # Each agent child now writes its OWN per-cycle log; the runner's
        # operator2.log stays single-encoding ASCII. The watchdog's
        # newest-operator*.log freshness check still works (a fresh agent
        # log lands every cycle).
        $agentLog = "C:\Users\stefa\look\loop\operator_agent_{0}.log" -f (Get-Date -Format 'yyyyMMdd_HHmmss')
        $childCmd = "opencode.cmd run -m deepseek/deepseek-v4-flash 'Read C:\Users\stefa\look\loop\OPERATOR_CHARTER.md and EXECUTE it now. One pass: run the procedure steps 1-7 in order, act strictly within the MAY list, log everything, then exit.' *>> '$agentLog'"
        $b64 = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($childCmd))
        $child = Start-Process -FilePath "powershell.exe" `
            -ArgumentList @('-NoProfile', '-EncodedCommand', $b64) `
            -WorkingDirectory "C:\Users\stefa\look" -WindowStyle Hidden -PassThru

        Log "agent spawned (child pid $($child.Id))"
        $exited = $child.WaitForExit(900000)   # 15 minutes
        if (-not $exited) {
            taskkill /PID $child.Id /T /F 2>&1 | Out-Null
            Log "TIMEOUT: operator killed at 15 min (as designed)"
        } else {
            Log "agent exited code $($child.ExitCode)"
        }
    } catch {
        Log "CYCLE ERROR: $($_.Exception.Message)"
    }

    # Next cycle at the 20-minute mark
    Start-Sleep -Seconds 1200
}
