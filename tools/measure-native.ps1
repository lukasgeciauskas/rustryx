# Measures a native Rustryx app: time to its window, idle memory, idle CPU and binary size.
# Usage: powershell -File tools/measure-native.ps1 -Exe target/release/lam-asm-example.exe
#   [-Runs 5] [-IdleSeconds 30] [-SettleSeconds 5] [-Json out.json] [-Visible]
#
# The app runs headless (LAM_ASM_HEADLESS=1 and GALLERY_HEADLESS=1): its window opens off
# every display, never takes focus and stays out of the taskbar, so nothing appears on
# screen. -Visible opens it normally.
#
# - windowMs: from starting the process to its first visible top-level window, per run.
# - idle: after the window has settled, the process's CPU time over -IdleSeconds as a share
#   of one core, and its working set and private bytes at the end (the last run).
# - idle.threads: the threads that used CPU while idle, by name, busiest first: what wakes
#   an app that has nothing to do.

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [int]$Runs = 5,
    [int]$IdleSeconds = 30,
    [int]$SettleSeconds = 5,
    [string]$Json = "",
    [switch]$Visible
)

. (Join-Path $PSScriptRoot "capture-common.ps1")

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class RustryxThreads {
    [DllImport("kernel32.dll")] static extern IntPtr OpenThread(uint access, bool inherit, uint id);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll")] static extern int GetThreadDescription(IntPtr thread, out IntPtr description);
    [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr memory);
    // The name a thread was given (Rust's std names its threads), or "".
    public static string Name(int id) {
        IntPtr thread = OpenThread(0x0800, false, (uint)id);
        if (thread == IntPtr.Zero) return "";
        IntPtr text;
        string name = "";
        if (GetThreadDescription(thread, out text) >= 0 && text != IntPtr.Zero) {
            name = Marshal.PtrToStringUni(text);
            LocalFree(text);
        }
        CloseHandle(thread);
        return name;
    }
}
"@

# Each thread's CPU time in milliseconds, by thread id.
function Get-ThreadCpu($process) {
    $times = @{}
    foreach ($thread in $process.Threads) {
        try { $times[$thread.Id] = $thread.TotalProcessorTime.TotalMilliseconds } catch {}
    }
    return $times
}

if (-not $Visible) {
    [Environment]::SetEnvironmentVariable("LAM_ASM_HEADLESS", "1", "Process")
    [Environment]::SetEnvironmentVariable("GALLERY_HEADLESS", "1", "Process")
}
$path = (Resolve-Path -LiteralPath $Exe).Path
$windowMs = @()
$idle = $null
for ($run = 1; $run -le $Runs; $run++) {
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    # Hidden: a console program's console window would take focus.
    $p = Start-Process -FilePath $path -PassThru -WindowStyle Hidden
    $hwnd = [IntPtr]::Zero
    while ($watch.ElapsedMilliseconds -lt 20000) {
        $hwnd = [RustryxCapture]::LargestWindow([uint32]$p.Id)
        if ($hwnd -ne [IntPtr]::Zero) { break }
        $p.Refresh()
        if ($p.HasExited) { break }
        Start-Sleep -Milliseconds 2
    }
    $shown = $watch.ElapsedMilliseconds
    if ($hwnd -eq [IntPtr]::Zero) {
        Write-Output "run $($run): no window (exited: $($p.HasExited))"
        Stop-Process -Id $p.Id -Confirm:$false -ErrorAction SilentlyContinue
        exit 1
    }
    $windowMs += $shown
    if ($run -eq $Runs) {
        Start-Sleep -Seconds $SettleSeconds
        $p.Refresh()
        $cpu0 = $p.TotalProcessorTime.TotalMilliseconds
        $threads0 = Get-ThreadCpu $p
        $t0 = [System.Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Seconds $IdleSeconds
        $p.Refresh()
        $cpuMs = $p.TotalProcessorTime.TotalMilliseconds - $cpu0
        $threads1 = Get-ThreadCpu $p
        $busy = @()
        foreach ($id in $threads1.Keys) {
            $before = 0
            if ($threads0.ContainsKey($id)) { $before = $threads0[$id] }
            $used = $threads1[$id] - $before
            if ($used -ge 1) {
                $name = [RustryxThreads]::Name($id)
                if ($name -eq "") { $name = "(unnamed)" }
                $busy += [pscustomobject]@{ name = $name; cpuMs = [math]::Round($used, 1) }
            }
        }
        $byName = $busy | Group-Object name | ForEach-Object {
            [pscustomobject]@{ name = $_.Name; cpuMs = [math]::Round(($_.Group | Measure-Object cpuMs -Sum).Sum, 1); threads = $_.Count }
        } | Sort-Object cpuMs -Descending
        $idle = [ordered]@{
            seconds          = [math]::Round($t0.Elapsed.TotalSeconds, 1)
            cpuMs            = [math]::Round($cpuMs, 1)
            cpuPctOfOneCore  = [math]::Round(100 * $cpuMs / $t0.Elapsed.TotalMilliseconds, 2)
            workingSetMB     = [math]::Round($p.WorkingSet64 / 1MB, 1)
            privateMB        = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
            peakWorkingSetMB = [math]::Round($p.PeakWorkingSet64 / 1MB, 1)
            threadCount      = $p.Threads.Count
            handles          = $p.HandleCount
            threads          = @($byName)
        }
    }
    Stop-Process -Id $p.Id -Confirm:$false -ErrorAction SilentlyContinue
    $p.WaitForExit(5000) | Out-Null
    Start-Sleep -Milliseconds 300
}
$sorted = $windowMs | Sort-Object
$result = [ordered]@{
    exe            = $Exe
    exeMB          = [math]::Round((Get-Item -LiteralPath $path).Length / 1MB, 1)
    headless       = (-not $Visible)
    windowMs       = $windowMs
    windowMsMedian = $sorted[[int][math]::Floor(($sorted.Count - 1) / 2)]
    idle           = $idle
}
$text = $result | ConvertTo-Json -Depth 5
if ($Json -ne "") { $text | Out-File -FilePath $Json -Encoding utf8 }
Write-Output $text
