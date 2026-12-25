# interrupt.ps1 <program> <arguments> <line> <milliseconds> <result>: runs in a console of its own,
# starts the smoke test there and presses Ctrl-C so long after that line. Then it says what is left.
param([string]$Program, [string]$Arguments, [string]$Line, [int]$Pause, [string]$Result)
$out = "$Result.out"
function Say($text) { Add-Content -Path $Result -Value $text }
Say "######## Ctrl-C, $Pause ms after `"$Line`": $Program $Arguments"

function Left {
    Get-CimInstance Win32_Process | Where-Object {
        $_.Name -in 'intellect-v2.exe', 'msedgewebview2.exe', 'xtask.exe' -or
        $_.CommandLine -match '== look|SMOKE_ARGUMENTS'
    } | ForEach-Object { "$($_.ProcessId) $($_.ParentProcessId) $($_.Name)" }
    Get-ChildItem $env:TEMP -Filter 'intellect-smoke-*' | ForEach-Object { $_.FullName }
    $list = 'Microsoft\Windows\CurrentVersion\Uninstall\*'
    Get-ItemProperty "HKLM:\SOFTWARE\$list", "HKLM:\SOFTWARE\WOW6432Node\$list", "HKCU:\SOFTWARE\$list" `
        -ErrorAction SilentlyContinue | Where-Object DisplayName -eq 'Intellect V2' |
        ForEach-Object { "installed: $($_.DisplayName)" }
}

try {
    Add-Type -Namespace Trial -Name Console -MemberDefinition @'
[DllImport("kernel32.dll")] public static extern bool SetConsoleCtrlHandler(IntPtr handler, bool add);
[DllImport("kernel32.dll")] public static extern bool GenerateConsoleCtrlEvent(uint what, uint group);
'@
    # What this starts takes Ctrl-C, as in a console that a user has opened. This script does not.
    $null = [Trial.Console]::SetConsoleCtrlHandler([IntPtr]::Zero, $false)
    $run = Start-Process $Program -ArgumentList $Arguments -NoNewWindow -PassThru `
        -RedirectStandardOutput $out -RedirectStandardError "$Result.err"
    $null = $run.Handle
    $null = [Trial.Console]::SetConsoleCtrlHandler([IntPtr]::Zero, $true)
    while (-not $run.HasExited -and
        -not (Select-String -Quiet -SimpleMatch $Line $out -ErrorAction SilentlyContinue)) {
        Start-Sleep -Milliseconds 50
    }
    Start-Sleep -Milliseconds $Pause
    Say '## before'
    Left | ForEach-Object { Say $_ }
    Say "## sent: $([Trial.Console]::GenerateConsoleCtrlEvent(0, 0))"
    $ended = $run.WaitForExit(20000)
    Say "## the first process has ended: $ended, with $($run.ExitCode)"
    foreach ($seconds in 0..90) {
        $now = @(Left)
        if ($now.Count -eq 0) { break }
        Start-Sleep -Seconds 1
    }
    if ($now.Count -eq 0) { $now = 'nothing is left' }
    Say "## after $seconds s: $($now -join '; ')"
} catch {
    Say "the trial itself failed: $_"
}
Say '## what it said'
Get-Content $out, "$Result.err" | Where-Object { $_ -notmatch '^  ' } | ForEach-Object { Say $_ }
