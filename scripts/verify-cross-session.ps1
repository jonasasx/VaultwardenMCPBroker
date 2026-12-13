<#
.SYNOPSIS
  Checks that the daemon and its clients work across Windows sessions (Windows PowerShell 5.1).

.DESCRIPTION
  Builds a debug binary, copies it into a temporary folder, starts a daemon from that copy in the interactive
  session of the current user through a scheduled task (LogonType Interactive, run level Limited: the session and
  the filtered token that a person gets when he signs in through remote desktop), then runs clients from the
  session of THIS script, which may be another one (for example a service session 0 with a full administrator
  token, where agents run). It checks:

    1. `status` from this session reaches the daemon and exits with 0;
    2. a client that an update renamed aside (`<name>.old-<digits>` next to the daemon program) is served and
       the journal marks it as outdated;
    3. a program of another name is refused and the journal says `peer image mismatch`: the check is not off;
    4. the journal has no refusal of the first client.

  Everything lives in the work folder and in one scheduled task; both are removed at the end. The installed copy
  of the program, its data and its autostart are not touched: the data folder is passed with `--data-dir`.

.PARAMETER WorkDir
  Folder for the copy of the program, the data and the log. Default: a new folder in the system temp folder.

.PARAMETER TargetDir
  Cargo target directory (`CARGO_TARGET_DIR`). Default: `<WorkDir>\target`.

.PARAMETER SkipBuild
  Use the binary that is already in `<TargetDir>\debug`.

.PARAMETER RequireCrossSession
  Fail when the daemon and the client turn out to be in the same session.

.PARAMETER Keep
  Keep the work folder (the scheduled task and the daemon are removed anyway).

.EXAMPLE
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-cross-session.ps1 -RequireCrossSession
#>
[CmdletBinding()]
param(
    [string]$WorkDir = '',
    [string]$TargetDir = '',
    [switch]$SkipBuild,
    [switch]$RequireCrossSession,
    [switch]$Keep
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

$repo = Split-Path -Parent $PSScriptRoot
$id = [guid]::NewGuid().ToString('N').Substring(0, 8)
if (-not $WorkDir) { $WorkDir = Join-Path ([IO.Path]::GetTempPath()) "vw-cross-session-$id" }
if (-not $TargetDir) { $TargetDir = Join-Path $WorkDir 'target' }
$WorkDir = [IO.Path]::GetFullPath($WorkDir)
$TargetDir = [IO.Path]::GetFullPath($TargetDir)
$bin = Join-Path $WorkDir 'bin'
$data = Join-Path $WorkDir 'data'
$taskName = "vw-cross-session-$id"
$exeName = 'vaultwarden-mcp-broker.exe'
$daemonExe = Join-Path $bin $exeName
$failures = New-Object System.Collections.Generic.List[string]
$daemonPid = 0

function Step([string]$text) { Write-Host ("== " + $text) }
function Check([bool]$ok, [string]$text) {
    if ($ok) { Write-Host ("  ok    " + $text) }
    else { Write-Host ("  FAIL  " + $text); $failures.Add($text) }
}

function Invoke-Client([string]$exe) {
    # a client of the daemon: `status` over the IPC. stderr is merged so that a refusal text is visible.
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exe
    $psi.Arguments = 'status --data-dir "' + $data + '"'
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    $out = $p.StandardOutput.ReadToEnd()
    $err = $p.StandardError.ReadToEnd()
    if (-not $p.WaitForExit(60000)) { try { $p.Kill() } catch { } }
    return [pscustomobject]@{ Pid = $p.Id; Exit = $p.ExitCode; Out = ($out + $err).Trim() }
}

function Read-Journal {
    $events = @()
    $dir = Join-Path $data 'audit'
    if (Test-Path $dir) {
        foreach ($f in Get-ChildItem $dir -Filter '*.jsonl') {
            foreach ($line in Get-Content -LiteralPath $f.FullName -Encoding UTF8) {
                if ($line.Trim()) { $events += ($line | ConvertFrom-Json) }
            }
        }
    }
    return $events
}

function Prop($o, [string]$name) {
    if ($o.PSObject.Properties.Name -contains $name) { return $o.$name } else { return $null }
}

try {
    New-Item -ItemType Directory -Force -Path $bin, $data | Out-Null

    if (-not $SkipBuild) {
        Step 'build (debug)'
        $env:CARGO_TARGET_DIR = $TargetDir
        Push-Location $repo
        try {
            & cargo build -p broker --locked
            if ($LASTEXITCODE -ne 0) { throw "cargo build failed with $LASTEXITCODE" }
        } finally { Pop-Location }
    }
    $built = Join-Path (Join-Path $TargetDir 'debug') $exeName
    if (-not (Test-Path $built)) { throw "no binary at $built" }
    Copy-Item $built $daemonExe
    # a client from before an update, and a program that is not ours
    Copy-Item $built (Join-Path $bin ($exeName + '.old-1797153932746'))
    Copy-Item $built (Join-Path $bin 'other-program.exe')

    Step 'start the daemon in the interactive session of the user (scheduled task, Interactive, Limited)'
    $user = [Security.Principal.WindowsIdentity]::GetCurrent().Name
    $action = New-ScheduledTaskAction -Execute $daemonExe -Argument ('daemon --data-dir "' + $data + '"')
    $principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
    $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Minutes 15)
    Register-ScheduledTask -TaskName $taskName -Action $action -Principal $principal -Settings $settings | Out-Null
    Start-ScheduledTask -TaskName $taskName

    $info = Join-Path $data 'daemon.json'
    for ($i = 0; $i -lt 60 -and -not (Test-Path $info); $i++) { Start-Sleep -Milliseconds 500 }
    if (-not (Test-Path $info)) { throw 'the daemon did not start in 30 s (is the user signed in to an interactive session?)' }
    $daemonPid = [int](Get-Content -LiteralPath $info -Raw | ConvertFrom-Json).pid
    $daemonProc = Get-Process -Id $daemonPid
    $mySession = [System.Diagnostics.Process]::GetCurrentProcess().SessionId
    Write-Host ("  daemon pid {0} in session {1}; this script in session {2}" -f $daemonPid, $daemonProc.SessionId, $mySession)
    $cross = ($daemonProc.SessionId -ne $mySession)
    if ($RequireCrossSession) { Check $cross 'the daemon and the client are in different sessions' }
    elseif (-not $cross) { Write-Host '  note  same session: run this script from another session for a cross-session check' }

    Step 'client 1: the program itself (status)'
    $r1 = Invoke-Client $daemonExe
    Write-Host ("  exit {0}: {1}" -f $r1.Exit, ($r1.Out -replace '\s+', ' '))
    Check ($r1.Exit -eq 0) 'status exits with 0'
    Check ($r1.Out -match '\d+\.\d+\.\d+') 'status prints the version of the daemon'

    Step 'client 2: the program renamed aside by an update (<name>.old-<digits>)'
    $oldExe = Join-Path $bin ($exeName + '.old-1797153932746')
    $r2 = Invoke-Client $oldExe
    Write-Host ("  exit {0}: {1}" -f $r2.Exit, ($r2.Out -replace '\s+', ' '))
    Check ($r2.Exit -eq 0) 'the outdated client is served'

    Step 'client 3: another program (must be refused)'
    $r3 = Invoke-Client (Join-Path $bin 'other-program.exe')
    Write-Host ("  exit {0}: {1}" -f $r3.Exit, ($r3.Out -replace '\s+', ' '))
    Check ($r3.Exit -ne 0) 'a program of another name is refused'

    Step 'journal'
    $ipc = @(Read-Journal | Where-Object { (Prop $_ 'tool') -eq 'ipc' })
    foreach ($e in $ipc) { Write-Host ("  " + ($e | ConvertTo-Json -Compress)) }
    Check (@($ipc | Where-Object { (Prop $_ 'pid') -eq $r1.Pid }).Count -eq 0) 'no entry for the first client'
    Check (@($ipc | Where-Object { (Prop $_ 'pid') -eq $r2.Pid -and (Prop $_ 'status') -eq 'ok' -and ([string](Prop $_ 'note')) -match 'outdated' }).Count -ge 1) 'the renamed client is journalled as outdated'
    Check (@($ipc | Where-Object { (Prop $_ 'pid') -eq $r3.Pid -and (Prop $_ 'error') -eq 'peer image mismatch' }).Count -ge 1) 'the other program is journalled as peer image mismatch'
    Check (@($ipc | Where-Object { (Prop $_ 'error') -eq 'peer image unknown' }).Count -eq 0) 'no client was left unverified for an unreadable image'
}
catch {
    Write-Host ("ERROR: " + $_.Exception.Message)
    $failures.Add($_.Exception.Message)
}
finally {
    Step 'clean up'
    try { Unregister-ScheduledTask -TaskName $taskName -Confirm:$false -ErrorAction SilentlyContinue } catch { }
    if ($daemonPid -ne 0) {
        try {
            $p = Get-Process -Id $daemonPid -ErrorAction SilentlyContinue
            # the pid comes from the daemon.json of our own data folder; when the path of the process can be read it
            # must be the copy in the work folder
            $path = $null
            try { $path = $p.Path } catch { }
            if ($p -and ((-not $path) -or ($path -ieq $daemonExe))) { Stop-Process -Id $daemonPid -Force; $p.WaitForExit(10000) | Out-Null }
        } catch { }
    }
    if (-not $Keep) {
        for ($i = 0; $i -lt 20 -and (Test-Path $WorkDir); $i++) {
            try { Remove-Item -LiteralPath $WorkDir -Recurse -Force -ErrorAction Stop } catch { Start-Sleep -Milliseconds 500 }
        }
        if (Test-Path $WorkDir) { Write-Host "  could not remove $WorkDir" }
    } else {
        Write-Host "  kept: $WorkDir"
    }
}

if ($failures.Count -eq 0) { Write-Host 'PASS'; exit 0 }
Write-Host ('FAIL: ' + ($failures -join '; '))
exit 1
