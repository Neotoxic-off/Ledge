# Starts Ledge, saves a picture of the bottom of each screen, reports its memory and processor use, then closes it.
# Usage: powershell -File tests/screenshot.ps1 -Folder <where to save> [-Program target\release\ledge.exe]
param(
    [Parameter(Mandatory)][string]$Folder,
    [string]$Program = "$PSScriptRoot\..\target\release\ledge.exe",
    [int]$StripHeight = 140
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Namespace Ledge -Name Dpi -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();'
[void][Ledge.Dpi]::SetProcessDPIAware()
$Program = (Resolve-Path $Program).Path

function Save-Strip([Windows.Forms.Screen]$Screen, [string]$Path) {
    $area = $Screen.Bounds
    $picture = New-Object Drawing.Bitmap $area.Width, $StripHeight
    $graphics = [Drawing.Graphics]::FromImage($picture)
    $graphics.CopyFromScreen($area.Left, $area.Bottom - $StripHeight, 0, 0, $picture.Size)
    $picture.Save($Path)
    $graphics.Dispose()
    $picture.Dispose()
}

$ledge = Start-Process $Program -PassThru
try {
    Start-Sleep -Seconds 2
    if ($ledge.HasExited) { throw "Ledge stopped with code $($ledge.ExitCode)" }
    $index = 0
    foreach ($screen in [Windows.Forms.Screen]::AllScreens) {
        Save-Strip $screen (Join-Path $Folder "screen$index.png")
        "screen${index}: bounds $($screen.Bounds), work area $($screen.WorkingArea)"
        $index++
    }
    $ledge.Refresh()
    $before = $ledge.TotalProcessorTime
    Start-Sleep -Seconds 5
    $ledge.Refresh()
    $busy = ($ledge.TotalProcessorTime - $before).TotalSeconds / 5 / [Environment]::ProcessorCount * 100
    'memory: working set {0:N1} MB, private {1:N1} MB; processor at rest {2:N2} %' -f ($ledge.WorkingSet64 / 1MB), ($ledge.PrivateMemorySize64 / 1MB), $busy
}
finally {
    Start-Process $Program -ArgumentList restore -Wait
}
