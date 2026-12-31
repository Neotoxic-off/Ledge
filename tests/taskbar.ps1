# Checks on the real desktop that Ledge hides the taskbar and always gives it back.
# Usage: powershell -File tests/taskbar.ps1 [-Program target\release\ledge.exe]
param([string]$Program = "$PSScriptRoot\..\target\release\ledge.exe")

$ErrorActionPreference = 'Stop'
$Program = (Resolve-Path $Program).Path
$Journal = Join-Path $env:LOCALAPPDATA 'Ledge\restore.json'

Add-Type -Namespace Ledge -Name Native -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern uint RegisterWindowMessage(string name);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr window, int command);
[DllImport("user32.dll")] public static extern IntPtr GetShellWindow();
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr process);
[StructLayout(LayoutKind.Sequential)] public struct AppBarData { public int Size; public IntPtr Window; public uint Callback; public uint Edge; public int L, T, R, B; public IntPtr Param; }
[DllImport("shell32.dll")] public static extern IntPtr SHAppBarMessage(uint message, ref AppBarData request);
'@

function Get-Owner([IntPtr]$Window) { $owner = 0; [void][Ledge.Native]::GetWindowThreadProcessId($Window, [ref]$owner); $owner }
# Other programs own windows of the same class: only Explorer's count, and only they are touched.
function Get-Taskbars {
    $explorer = Get-Owner ([Ledge.Native]::GetShellWindow())
    foreach ($class in 'Shell_TrayWnd', 'Shell_SecondaryTrayWnd') {
        $window = [IntPtr]::Zero
        while (($window = [Ledge.Native]::FindWindowEx([IntPtr]::Zero, $window, $class, [NullString]::Value)) -ne [IntPtr]::Zero) { if ((Get-Owner $window) -eq $explorer) { $window } }
    }
}
function Get-VisibleCount { @(Get-Taskbars | Where-Object { [Ledge.Native]::IsWindowVisible($_) }).Count }
function Get-AppBarFlags {
    $request = New-Object Ledge.Native+AppBarData
    $request.Size = [Runtime.InteropServices.Marshal]::SizeOf($request)
    [Ledge.Native]::SHAppBarMessage(4, [ref]$request).ToInt64()
}
function Wait-Until([scriptblock]$Condition, [double]$Seconds) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $Condition)) {
        if ($clock.Elapsed.TotalSeconds -gt $Seconds) { return $null }
        Start-Sleep -Milliseconds 25
    }
    [math]::Round($clock.Elapsed.TotalSeconds, 2)
}
$failures = 0
function Assert-Within([string]$Name, [scriptblock]$Condition, [double]$Seconds) {
    $elapsed = Wait-Until $Condition $Seconds
    if ($null -eq $elapsed) { $script:failures++; "FAIL $Name (not within $Seconds s)" } else { "ok   $Name ($elapsed s)" }
}
function Start-Ledge { Start-Process $Program -PassThru }

$count = Get-VisibleCount
$flags = Get-AppBarFlags
"before: $count visible taskbar(s), flags $flags"
if ($count -eq 0) { throw 'The taskbar is already hidden; run `ledge restore` first.' }
$restored = { (Get-VisibleCount) -eq $count -and (Get-AppBarFlags) -eq $flags -and -not (Test-Path $Journal) }
$hidden = { (Get-VisibleCount) -eq 0 }

$ledge = $null
try {
    $ledge = Start-Ledge
    Assert-Within 'start hides every taskbar' $hidden 5
    Get-Taskbars | ForEach-Object { [void][Ledge.Native]::ShowWindowAsync($_, 8) }
    Start-Sleep -Milliseconds 300
    Assert-Within 'a taskbar that shows itself is hidden again' $hidden 1
    $shell = [Ledge.Native]::FindWindow('Ledge.Shell', [NullString]::Value)
    [void][Ledge.Native]::PostMessage($shell, [Ledge.Native]::RegisterWindowMessage('TaskbarCreated'), [IntPtr]::Zero, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 300
    Assert-Within 'the TaskbarCreated message keeps it hidden' $hidden 1
    Start-Sleep -Seconds 2
    $ledge.Refresh()
    "info: working set {0:N1} MB, CPU {1:N0} ms" -f ($ledge.WorkingSet64 / 1MB), $ledge.TotalProcessorTime.TotalMilliseconds

    Stop-Process -Id $ledge.Id -Force
    Assert-Within 'a killed Ledge gives the taskbar back' $restored 5

    $ledge = Start-Ledge
    Assert-Within 'second start hides every taskbar' $hidden 5
    [void][Ledge.Native]::NtSuspendProcess($ledge.Handle)
    Assert-Within 'a hung Ledge gives the taskbar back' $restored 15
    Stop-Process -Id $ledge.Id -Force

    $ledge = Start-Ledge
    Assert-Within 'third start hides every taskbar' $hidden 5
    Start-Process $Program -ArgumentList restore -Wait
    Assert-Within '`ledge restore` closes Ledge and gives the taskbar back' { (& $restored) -and $ledge.HasExited } 5
}
finally {
    if ($ledge -and -not $ledge.HasExited) { Stop-Process -Id $ledge.Id -Force }
    Start-Sleep -Milliseconds 500
    Start-Process $Program -ArgumentList restore -Wait
    "after: $(Get-VisibleCount) visible taskbar(s), flags $(Get-AppBarFlags)"
}
exit $failures
