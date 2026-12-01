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
# - idle.cyclePctOfOneCore: the same share from the processor's cycle counter. The clock
#   behind cpuMs only sees a thread that is running when the timer ticks (64 times a second),
#   so many short wakeups can read as 0; the cycle counter counts all of them.
# - display: the compositor's refresh rate and whether it is composing. With the display
#   asleep or a full-screen game in front, a wait for the next frame returns at once and an
#   app that draws every frame falls back to a timer; compare runs taken in the same state.
# - idle.wakeupsPerSecond: how often the process's threads were scheduled while idle (context
#   switches a second, from Windows' thread counters), and idle.wakeups: the same by thread
#   name. An app with no frame loop and no timers is near zero.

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
    [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    [DllImport("dwmapi.dll")] static extern int DwmFlush();
    [DllImport("dwmapi.dll")] static extern int DwmGetCompositionTimingInfo(IntPtr hwnd, ref DwmTimingInfo info);
    [StructLayout(LayoutKind.Sequential, Pack = 1)]
    public struct DwmTimingInfo {
        public uint cbSize; public uint rateRefreshNumerator; public uint rateRefreshDenominator;
        public ulong qpcRefreshPeriod; public uint rateComposeNumerator; public uint rateComposeDenominator;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst = 264)] public byte[] rest;
    }
    // The processor cycles a process has used.
    public static double Cycles(IntPtr process) {
        ulong cycles;
        return QueryProcessCycleTime(process, out cycles) ? (double)cycles : 0;
    }
    // The compositor's refresh rate in Hz, or 0.
    public static double RefreshHz() {
        DwmTimingInfo info = new DwmTimingInfo();
        info.cbSize = (uint)Marshal.SizeOf(typeof(DwmTimingInfo));
        if (DwmGetCompositionTimingInfo(IntPtr.Zero, ref info) != 0 || info.rateRefreshDenominator == 0) return 0;
        return (double)info.rateRefreshNumerator / info.rateRefreshDenominator;
    }
    // The mean time a wait for the compositor's next frame takes, in milliseconds.
    public static double FlushMs(int count) {
        System.Diagnostics.Stopwatch watch = System.Diagnostics.Stopwatch.StartNew();
        for (int i = 0; i < count; i++) DwmFlush();
        return watch.Elapsed.TotalMilliseconds / count;
    }
    [DllImport("ntdll.dll")] static extern int NtQueryInformationThread(IntPtr thread, int kind, out IntPtr value, int size, IntPtr returned);
    // Where a thread started (its Win32 start address), or 0.
    public static long Start(int id) {
        IntPtr thread = OpenThread(0x0040, false, (uint)id);
        if (thread == IntPtr.Zero) return 0;
        IntPtr address;
        int status = NtQueryInformationThread(thread, 9, out address, IntPtr.Size, IntPtr.Zero);
        CloseHandle(thread);
        return status == 0 ? address.ToInt64() : 0;
    }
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

# A thread's name, or for one without a name the module it started in, in brackets: the
# system's own threads (the graphics driver's, the compositor's) have no names.
function Get-ThreadLabel($process, $id) {
    $name = [RustryxThreads]::Name($id)
    if ($name -ne "") { return $name }
    $start = [RustryxThreads]::Start($id)
    if ($start -ne 0) {
        foreach ($module in $process.Modules) {
            $base = $module.BaseAddress.ToInt64()
            if ($start -ge $base -and $start -lt ($base + $module.ModuleMemorySize)) { return "(" + $module.ModuleName + ")" }
        }
    }
    return "(unnamed)"
}

# Each thread's context switches since it started, by thread id (the raw counter is the count).
function Get-ThreadSwitches($processId) {
    $counts = @{}
    try {
        Get-CimInstance Win32_PerfRawData_PerfProc_Thread -Filter "IDProcess = $processId" -ErrorAction Stop |
            ForEach-Object { $counts[[int]$_.IDThread] = [double]$_.ContextSwitchesPersec }
    } catch {}
    return $counts
}

if (-not $Visible) {
    [Environment]::SetEnvironmentVariable("LAM_ASM_HEADLESS", "1", "Process")
    [Environment]::SetEnvironmentVariable("GALLERY_HEADLESS", "1", "Process")
}
$path = (Resolve-Path -LiteralPath $Exe).Path
# Cycles a second of one core: the processor's nominal frequency.
$mhz = (Get-ItemProperty "HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0")."~MHz"
$refreshHz = [RustryxThreads]::RefreshHz()
$flushMs = [RustryxThreads]::FlushMs(20)
$display = [ordered]@{
    refreshHz = [math]::Round($refreshHz, 1)
    flushMs   = [math]::Round($flushMs, 2)
    # A wait that takes about a frame means the compositor is running.
    composing = ($refreshHz -gt 0 -and $flushMs -gt (500 / $refreshHz))
}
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
        $switches0 = Get-ThreadSwitches $p.Id
        $cycles0 = [RustryxThreads]::Cycles($p.Handle)
        $t0 = [System.Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Seconds $IdleSeconds
        $p.Refresh()
        $cpuMs = $p.TotalProcessorTime.TotalMilliseconds - $cpu0
        $threads1 = Get-ThreadCpu $p
        $elapsed = $t0.Elapsed.TotalSeconds
        $cycles = [RustryxThreads]::Cycles($p.Handle) - $cycles0
        $switches1 = Get-ThreadSwitches $p.Id
        $woken = @()
        foreach ($id in $switches1.Keys) {
            $before = 0
            if ($switches0.ContainsKey($id)) { $before = $switches0[$id] }
            $count = $switches1[$id] - $before
            if ($count -ge 1) {
                $woken += [pscustomobject]@{ name = (Get-ThreadLabel $p $id); count = $count }
            }
        }
        $wakeups = $woken | Group-Object name | ForEach-Object {
            [pscustomobject]@{ name = $_.Name; perSecond = [math]::Round(($_.Group | Measure-Object count -Sum).Sum / $elapsed, 1); threads = $_.Count }
        } | Sort-Object perSecond -Descending
        $wakeupsPerSecond = [math]::Round((($woken | Measure-Object count -Sum).Sum) / $elapsed, 1)
        $busy = @()
        foreach ($id in $threads1.Keys) {
            $before = 0
            if ($threads0.ContainsKey($id)) { $before = $threads0[$id] }
            $used = $threads1[$id] - $before
            if ($used -ge 1) {
                $busy += [pscustomobject]@{ name = (Get-ThreadLabel $p $id); cpuMs = [math]::Round($used, 1) }
            }
        }
        $byName = $busy | Group-Object name | ForEach-Object {
            [pscustomobject]@{ name = $_.Name; cpuMs = [math]::Round(($_.Group | Measure-Object cpuMs -Sum).Sum, 1); threads = $_.Count }
        } | Sort-Object cpuMs -Descending
        $idle = [ordered]@{
            seconds          = [math]::Round($t0.Elapsed.TotalSeconds, 1)
            cpuMs            = [math]::Round($cpuMs, 1)
            cpuPctOfOneCore  = [math]::Round(100 * $cpuMs / $t0.Elapsed.TotalMilliseconds, 2)
            cyclePctOfOneCore = [math]::Round(100 * $cycles / ($mhz * 1e6 * $elapsed), 3)
            workingSetMB     = [math]::Round($p.WorkingSet64 / 1MB, 1)
            privateMB        = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
            peakWorkingSetMB = [math]::Round($p.PeakWorkingSet64 / 1MB, 1)
            threadCount      = $p.Threads.Count
            handles          = $p.HandleCount
            threads          = @($byName)
            wakeupsPerSecond = $wakeupsPerSecond
            wakeups          = @($wakeups)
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
    display        = $display
    windowMs       = $windowMs
    windowMsMedian = $sorted[[int][math]::Floor(($sorted.Count - 1) / 2)]
    idle           = $idle
}
$text = $result | ConvertTo-Json -Depth 5
if ($Json -ne "") { $text | Out-File -FilePath $Json -Encoding utf8 }
Write-Output $text
