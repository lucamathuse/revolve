param(
    [string]$Exe = "target\release\revolve.exe",
    [double]$LimitMB = 10
)

$ErrorActionPreference = "Stop"

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Input {
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
}
"@

function Send-Keys([byte[]]$keys) {
    foreach ($key in $keys) { [Input]::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
    Start-Sleep -Milliseconds 60
    [array]::Reverse($keys)
    foreach ($key in $keys) { [Input]::keybd_event($key, 0, 2, [UIntPtr]::Zero) }
}

function Get-PrivateMB($id) {
    $process = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess = $id"
    [math]::Round($process.WorkingSetPrivate / 1MB, 2)
}

if (Get-Process revolve -ErrorAction SilentlyContinue) {
    Write-Error "Revolve is already running. Quit it first."
}

$process = Start-Process $Exe -PassThru
try {
    Start-Sleep -Seconds 3
    if ($process.HasExited) { Write-Error "Revolve exited right after starting (code $($process.ExitCode))." }
    $idle = Get-PrivateMB $process.Id

    Send-Keys @(0x11, 0x12, 0x20)
    Start-Sleep -Milliseconds 800
    $ring = [Input]::FindWindowW("Revolve.ring", [NullString]::Value)
    $opened = $ring -ne [IntPtr]::Zero -and [Input]::IsWindowVisible($ring)
    $open = Get-PrivateMB $process.Id
    Send-Keys @(0x1B)
}
finally {
    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
}

$peak = [math]::Max($idle, $open)
$lines = @(
    "| | Private working set |",
    "|---|---|",
    "| Idle | $idle MB |",
    "| Ring open | $(if ($opened) { "$open MB" } else { "ring didn't open on this machine" }) |",
    "| Limit | $LimitMB MB |"
)
$lines | Write-Output
if ($env:GITHUB_STEP_SUMMARY) { $lines | Out-File $env:GITHUB_STEP_SUMMARY -Append -Encoding utf8 }

if (-not $opened) { Write-Output "::warning::The ring didn't open, so only idle memory was checked." }
if ($peak -gt $LimitMB) {
    Write-Output "::error::Revolve uses $peak MB, over the $LimitMB MB limit."
    exit 1
}
