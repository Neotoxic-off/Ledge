# Starts Ledge, saves pictures of the bar and of the calendar while it opens and closes, reports memory and processor
# use, then closes Ledge. Clicks are posted to Ledge's own windows: the user's pointer does not move.
# Usage: powershell -File tests/screenshot.ps1 -Folder <where to save> [-Program target\release\ledge.exe]
param(
    [Parameter(Mandatory)][string]$Folder,
    [string]$Program = "$PSScriptRoot\..\target\release\ledge.exe",
    [int]$StripHeight = 140
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Namespace Ledge -Name Native -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
[StructLayout(LayoutKind.Sequential)] public struct Edges { public int Left, Top, Right, Bottom; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Edges edges);
'@
[void][Ledge.Native]::SetProcessDPIAware()
$Program = (Resolve-Path $Program).Path

function Save-Area([Drawing.Rectangle]$Area, [string]$Path) {
    $picture = New-Object Drawing.Bitmap $Area.Width, $Area.Height
    $graphics = [Drawing.Graphics]::FromImage($picture)
    $graphics.CopyFromScreen($Area.Location, [Drawing.Point]::Empty, $picture.Size)
    $picture.Save($Path)
    $graphics.Dispose()
    $picture.Dispose()
}

function Find-PrimaryClock {
    $window = [IntPtr]::Zero
    $edges = New-Object Ledge.Native+Edges
    while (($window = [Ledge.Native]::FindWindowEx([IntPtr]::Zero, $window, 'Ledge.Surface', 'Ledge clock')) -ne [IntPtr]::Zero) {
        [void][Ledge.Native]::GetWindowRect($window, [ref]$edges)
        if ($edges.Left -ge 0) { return @{ Window = $window; Edges = $edges } }
    }
    throw 'The clock was not found on the primary screen'
}

function Send-Click([IntPtr]$Window) {
    $WM_LBUTTONUP = 0x0202
    $position = [IntPtr]((20 -shl 16) -bor 20)
    [void][Ledge.Native]::PostMessage($Window, $WM_LBUTTONUP, [IntPtr]::Zero, $position)
}

# Saves the area above the clock at each instant, in milliseconds after a click.
function Save-Motion($Clock, [string]$Name, [int[]]$Instants) {
    $area = [Drawing.Rectangle]::FromLTRB($Clock.Edges.Left - 260, $Clock.Edges.Bottom - 440, $Clock.Edges.Right + 200, $Clock.Edges.Bottom + 6)
    Send-Click $Clock.Window
    $timer = [Diagnostics.Stopwatch]::StartNew()
    foreach ($instant in $Instants) {
        while ($timer.ElapsedMilliseconds -lt $instant) { Start-Sleep -Milliseconds 1 }
        $taken = $timer.ElapsedMilliseconds
        Save-Area $area (Join-Path $Folder ('{0}-{1:d4}.png' -f $Name, $instant))
        "$Name $instant ms: picture taken at $taken ms"
    }
}

function Write-Memory([string]$Moment) {
    $ledge.Refresh()
    '{0}: working set {1:N1} MB, private {2:N1} MB' -f $Moment, ($ledge.WorkingSet64 / 1MB), ($ledge.PrivateMemorySize64 / 1MB)
}

$ledge = Start-Process $Program -PassThru -RedirectStandardError (Join-Path $Folder 'errors.txt')
try {
    Start-Sleep -Seconds 2
    if ($ledge.HasExited) { throw "Ledge stopped with code $($ledge.ExitCode)" }
    $index = 0
    foreach ($screen in [Windows.Forms.Screen]::AllScreens) {
        $bottom = $screen.Bounds
        $bottom.Y = $bottom.Bottom - $StripHeight
        $bottom.Height = $StripHeight
        Save-Area $bottom (Join-Path $Folder "screen$index.png")
        "screen${index}: bounds $($screen.Bounds), work area $($screen.WorkingArea)"
        $index++
    }
    $ledge.Refresh()
    $before = $ledge.TotalProcessorTime
    Start-Sleep -Seconds 5
    $ledge.Refresh()
    $busy = ($ledge.TotalProcessorTime - $before).TotalSeconds / 5 / [Environment]::ProcessorCount * 100
    'processor at rest: {0:N2} %' -f $busy
    Write-Memory 'bar only'
    $clock = Find-PrimaryClock
    Save-Motion $clock 'open' 40, 120, 220, 900
    Write-Memory 'panel open'
    Save-Motion $clock 'close' 60, 800
    Write-Memory 'panel closed'
}
finally {
    Start-Process $Program -ArgumentList restore -Wait
}
