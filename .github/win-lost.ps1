# TEMPORARY, for `.github/workflows/win-lost.yml`. One part of the smoke test, as `cargo xtask smoke`
# makes it on Windows. `main` starts our app. `none` starts Edge in its place and installs nothing.
param([string]$part)
$variant = $env:VARIANT
$ErrorActionPreference = 'Stop'
$temp = "$env:RUNNER_TEMP\lost"
$data = "$temp\data"
$app = "$temp\installed\intellect-v2.exe"
$null = New-Item -ItemType Directory -Force $temp
function Say($text) { [Console]::Out.WriteLine("$(Get-Date -Format HH:mm:ss.fff) $text"); [Console]::Out.Flush() }

# The watch of the smoke test: WMI, netstat, WMI, a pause of 100 ms. It runs beside the parts that
# it runs beside there.
$watch = @'
$parent = Get-Process -Id PARENT; $null = $parent.Handle
$query = 'SELECT ProcessId, ParentProcessId, Name FROM Win32_Process'
while (-not $parent.HasExited) {
  Get-CimInstance -Query $query | ForEach-Object { "$($_.ProcessId) $($_.ParentProcessId) $($_.Name)" }
  netstat.exe -ano
  Get-CimInstance -Query $query | ForEach-Object { "$($_.ProcessId) $($_.ParentProcessId) $($_.Name)" }
  '== look'; Start-Sleep -Milliseconds 100
}
'@.Replace('PARENT', "$PID")
$watching = $null
function Watch {
  $code = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($watch))
  $script:watching = Start-Process powershell.exe -ArgumentList '-NoProfile', '-NonInteractive', '-EncodedCommand', $code `
    -NoNewWindow -PassThru -RedirectStandardOutput "$temp\watch.log"
}

function Msi($action) {
  $msi = (Get-ChildItem app\*_OWNER-BUILD.msi).FullName
  $run = Start-Process msiexec.exe -Wait -PassThru -ArgumentList `
    "/$action `"$msi`" /qn /norestart /l*v `"$temp\msiexec-$action.log`" INSTALLDIR=`"$temp\installed`""
  Say "msiexec /$action ended with $($run.ExitCode)"
  if ($run.ExitCode -notin 0, 3010) { exit 1 }
}

function Start-Check($step, $name) {
  $check = Start-Process $app -PassThru -RedirectStandardOutput "$temp\$name.log" -ArgumentList `
    "--data-dir `"$data`" --self-check $step `"$temp\$name.json`""
  $null = $check.Handle
  $check
}
function End-Of($program, $name) {
  if (-not $program.WaitForExit(120000)) { Say "$name hangs"; $program.Kill(); exit 1 }
  Say "$name ended with $($program.ExitCode)"
  if ($program.ExitCode -ne 0) {
    if (Test-Path "$temp\$name.json") { Say (Get-Content -Raw "$temp\$name.json") }
    exit 1
  }
}
function Wait-Ready($name) {
  foreach ($look in 1..600) {
    if ((Get-Content -Raw "$temp\$name.log" -ErrorAction SilentlyContinue) -match 'ready for a second start') { return }
    Start-Sleep -Milliseconds 100
  }
  Say "$name was not ready"; exit 1
}

# A window of Edge with a folder of its own, for as long as a step of the self-check takes.
function Edge($seconds) {
  $edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
  $window = Start-Process $edge -PassThru -ArgumentList "--user-data-dir=`"$temp\edge`" --no-first-run about:blank"
  Start-Sleep $seconds
  Stop-Process -Id $window.Id -Force -ErrorAction SilentlyContinue
  Get-Process msedge -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Say "Edge was there for $seconds s"
}

Say "$variant, ${part}: begins"
if ($part -in 'watch', 'first', 'second', 'instance') { Watch }
if ($variant -eq 'none') {
  switch ($part) {
    'watch' { Start-Sleep 15 }
    'first' { Edge 5 }
    'second' { Edge 3 }
    'instance' { Edge 3 }
    'over' { Edge 3 }
    'data' { Edge 5 }
    default { Start-Sleep 2 }
  }
} else {
  switch ($part) {
    'install' { Msi i }
    'watch' { Start-Sleep 15 }
    'first' { End-Of (Start-Check first first) first }
    'second' { End-Of (Start-Check second second) second }
    'instance' {
      $running = Start-Check instance instance
      Wait-Ready instance
      $second = Start-Process $app -PassThru -ArgumentList "--data-dir `"$data`""
      $null = $second.Handle
      End-Of $second second-start
      End-Of $running instance
    }
    'over' {
      $running = Start-Check instance over
      Wait-Ready over
      Msi fa
      $ended = $running.WaitForExit(5000)
      Say "the running app has ended: $ended"
      if (-not $ended) { $running.Kill() }
    }
    'data' { End-Of (Start-Check second over-data) over-data }
    'remove' { Msi x; Remove-Item -Recurse -Force $data }
  }
}
if ($watching) {
  $looks = (Select-String -Path "$temp\watch.log" -Pattern '^== look').Count
  Stop-Process -Id $watching.Id -Force -ErrorAction SilentlyContinue
  Say "the watch made $looks looks"
}
$all = [Diagnostics.Process]::GetProcesses()
Say "$variant, ${part}: over. $($all.Count) processes, $(($all | Measure-Object HandleCount -Sum).Sum) handles"
exit 0
