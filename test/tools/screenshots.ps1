# Takes the pictures in docs/images: the real program showing a made-up drive.
#   cargo build --release -p drivescope-app --features verify-hooks
#   powershell -ExecutionPolicy Bypass -File test/tools/screenshots.ps1 -Demo F:\Data
# The files of the made-up drive are sparse, so they take no space. The folder must not exist; it is removed at the end.
# The window opens on the second monitor when there is one. Your own settings and history are not touched.
param([Parameter(Mandatory)][string]$Demo, [string]$Exe, [string]$Out)
$root = Resolve-Path "$PSScriptRoot\..\.."
if (-not $Exe) { $Exe = "$root\target\release\DriveScopeNative.exe" }
if (-not $Out) { $Out = "$root\docs\images" }
$ErrorActionPreference = 'Stop'
if (Test-Path $Demo) { throw "$Demo exists: choose a folder that does not" }
$Exe = (Resolve-Path $Exe).Path; $Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing
Add-Type @"
using System; using System.IO; using System.Runtime.InteropServices; using Microsoft.Win32.SafeHandles;
public class W {
 [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
 [StructLayout(LayoutKind.Sequential)] public struct MI { public int cb; public R m; public R w; public uint f; }
 public delegate bool P(IntPtr h, IntPtr d, ref R r, IntPtr x);
 [DllImport("user32.dll")] public static extern bool EnumDisplayMonitors(IntPtr a, IntPtr b, P p, IntPtr d);
 [DllImport("user32.dll")] public static extern bool GetMonitorInfo(IntPtr h, ref MI m);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
 [DllImport("kernel32.dll", SetLastError = true)] static extern bool DeviceIoControl(SafeFileHandle h, uint c, IntPtr i, int n, IntPtr o, int m, out int r, IntPtr v);
 public static R Place() { R o = new R(); bool second = false; EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, delegate(IntPtr h, IntPtr d, ref R r, IntPtr x) { MI m = new MI(); m.cb = Marshal.SizeOf(typeof(MI)); GetMonitorInfo(h, ref m); bool other = (m.f & 1) == 0; if (other || !second) { o = m.w; second = second || other; } return true; }, IntPtr.Zero); return o; }
 public static void Sparse(string path, long size, DateTime at) {
  Directory.CreateDirectory(Path.GetDirectoryName(path));
  using (FileStream f = new FileStream(path, FileMode.Create)) { int n; if (!DeviceIoControl(f.SafeFileHandle, 0x900C4, IntPtr.Zero, 0, IntPtr.Zero, 0, out n, IntPtr.Zero)) throw new IOException("sparse"); f.SetLength(size); }
  File.SetLastWriteTime(path, at);
 }
}
"@
[void][W]::SetThreadDpiAwarenessContext([IntPtr](-4)); $m = [W]::Place()
$day = (Get-Date).Date.AddHours(10)
function New-Demo([string]$path, [double]$gb, [int]$age = 30) { [W]::Sparse("$Demo\$path", [long]($gb * 1GB), $day.AddDays(-$age)) }

$data = Join-Path ([IO.Path]::GetTempPath()) "drivescope-pictures-$PID"
$env:DRIVESCOPE_DATA_DIR = $data; $env:DRIVESCOPE_TEST_ROOT = $Demo
$app = $null
try {
  New-Item -ItemType Directory $data | Out-Null
  $old = @{
    'Videos\Holiday 2026\Harbour at night.mp4' = 18.4, 210; 'Videos\Holiday 2026\Coast drive.mp4' = 14.2, 209; 'Videos\Holiday 2026\Old town walk.mov' = 9.6, 208
    'Videos\Screen recordings\Demo take 2.mkv' = 7.8, 40; 'Videos\Screen recordings\Demo take 3.mkv' = 11.3, 39; 'Videos\Family\Birthday.mp4' = 6.1, 420
    'Photos\2026\Raw\Set A.zip' = 12.7, 150; 'Photos\2026\Raw\Set B.zip' = 10.9, 149; 'Photos\2025\Album.zip' = 15.3, 480; 'Photos\Prints\Large prints.psd' = 2.2, 90
    'Backups\Laptop 2026-08.zip' = 38.5, 140; 'Backups\Phone.tar.gz' = 17.6, 60
    'Games\Skyline\data\world.pak' = 34.2, 75; 'Games\Skyline\data\textures.pak' = 21.7, 75; 'Games\Skyline\data\audio.pak' = 6.4, 75; 'Games\Drift\levels.bin' = 19.8, 200; 'Games\Drift\cars.bin' = 12.1, 200
    'Projects\api\target\debug\deps.bin' = 8.9, 6; 'Projects\website\node_modules\packages.bin' = 1.9, 12; 'Projects\api\.venv\Lib\packages.bin' = 1.2, 33; 'Projects\films\Cut 4.mov' = 9.2, 25
    'Users\Sam\AppData\Local\Docker\wsl\disk\docker_data.vhdx' = 26.4, 2; 'Users\Sam\AppData\Local\wsl\ubuntu\ext4.vhdx' = 14.8, 3; 'Users\Sam\AppData\Local\npm-cache\_cacache\content.bin' = 2.7, 8
    'Users\Sam\Downloads\Installer images.iso' = 5.8, 300; 'Users\Sam\Downloads\Sample library.zip' = 7.3, 180; 'Users\Sam\Documents\Archive.pst' = 4.6, 15; 'Users\Sam\Music\Live set.flac' = 1.4, 500
  }
  foreach ($k in $old.Keys) { New-Demo $k $old[$k][0] $old[$k][1] }
  [IO.File]::WriteAllText("$Demo\Projects\api\Cargo.toml", ''); [IO.File]::WriteAllText("$Demo\Projects\api\.venv\pyvenv.cfg", '')
  # Small files, so the counts look like a drive's
  foreach ($d in 'Photos\2026\June', 'Photos\2026\July', 'Users\Sam\Documents\Notes', 'Projects\website\src', 'Users\Sam\Music\Albums') { foreach ($n in 1..120) { New-Demo ("$d\Item {0:000}.dat" -f $n) 0.012 (20 + $n) } }

  $A = [Windows.Automation.AutomationElement]; $anything = [Windows.Automation.Condition]::TrueCondition
  function Start-App([long]$free) {
    $env:DRIVESCOPE_TEST_DRIVE = (@{ label = 'Data'; total = 1000204886016; free = $free } | ConvertTo-Json -Compress)
    $env:DRIVESCOPE_TEST_APPS = (ConvertTo-Json -Compress @(
      @{ name = 'Skyline'; publisher = 'Example Games'; version = '2.4'; type = 'desktop'; path = "$Demo\Games\Skyline"; bytes = $null },
      @{ name = 'Drift'; publisher = 'Example Games'; version = '1.9'; type = 'desktop'; path = "$Demo\Games\Drift"; bytes = $null }))
    $script:app = Start-Process $Exe -PassThru
    foreach ($i in 1..100) { Start-Sleep -Milliseconds 50; $app.Refresh(); if ($app.MainWindowHandle -ne 0) { break } }
    $script:h = $app.MainWindowHandle
    [void][W]::SetWindowPos($h, [IntPtr]::Zero, $m.L + 40, $m.T + 40, 1280, 820, 0x14); Start-Sleep -Milliseconds 1200
    # The first window seen is not always the one that stays
    $app.Refresh(); $script:h = $app.MainWindowHandle
  }
  function Stop-App { [void]$app.CloseMainWindow(); if (-not $app.WaitForExit(5000)) { $app.Kill() } }
  function Get-Named([string]$like, [string]$kind = '.') { $A::FromHandle($h).FindAll('Descendants', $anything) | Where-Object { $_.Current.Name -like $like -and $_.Current.ControlType.ProgrammaticName -match $kind } | Select-Object -First 1 }
  function Invoke-Named([string]$like, [string]$kind = 'Button|TabItem|RadioButton|ListItem|CheckBox') {
    foreach ($i in 1..20) { $e = Get-Named $like $kind; if ($e) { break }; Start-Sleep -Milliseconds 250 }
    if (-not $e) { throw "Not on screen: $like (window $h, closed $($app.HasExited), sees: $(($A::FromHandle($h).FindAll('Descendants', $anything) | ForEach-Object { $_.Current.Name }) -join '; '))" }
    $p = $null
    foreach ($t in [Windows.Automation.InvokePattern], [Windows.Automation.TogglePattern], [Windows.Automation.SelectionItemPattern]) { if ($e.TryGetCurrentPattern($t::Pattern, [ref]$p)) { if ($p -is [Windows.Automation.InvokePattern]) { $p.Invoke() } elseif ($p -is [Windows.Automation.TogglePattern]) { $p.Toggle() } else { $p.Select() }; Start-Sleep -Milliseconds 1300; return } }
    if ($e.TryGetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$p)) { $p.Expand(); Start-Sleep -Milliseconds 1300; return }
    throw "Cannot press: $like ($($e.Current.ControlType.ProgrammaticName), $(($e.GetSupportedPatterns() | ForEach-Object ProgrammaticName) -join ', '))"
  }
  function Save-Picture([string]$name) {
    $r = New-Object W+R; [void][W]::GetClientRect($h, [ref]$r)
    $b = New-Object Drawing.Bitmap $r.Rt, $r.B; $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc(); [void][W]::PrintWindow($h, $dc, 3); $g.ReleaseHdc($dc)
    $b.Save("$Out\$name.png"); $g.Dispose(); $b.Dispose(); "  $name.png"
  }
  function Start-Scan { Invoke-Named 'Full scan*'; Invoke-Named 'Scan drive' 'Button'; Start-Sleep 3 }

  # First visit, six days ago
  Start-App 612477000000; Start-Scan; Stop-App
  $file = "$data\scan-history.json"; $text = [IO.File]::ReadAllText($file); [IO.File]::WriteAllText("$data\seen.json", $text)
  $now = [DateTimeOffset]::UtcNow; $then = $now.AddDays(-6)
  $text = [regex]::Replace($text, '\b1[78]\d{11}\b', { param($x) [string]([long]$x.Value - 518400000) })
  $text = [regex]::Replace($text, '\d{4}-\d\d-\d\dT[\d:.]+Z', { param($x) ([DateTimeOffset]::Parse($x.Value)).AddDays(-6).UtcDateTime.ToString('yyyy-MM-ddTHH:mm:ss.fffZ') })
  [IO.File]::WriteAllText($file, $text)

  # What happened since
  New-Demo 'Videos\Screen recordings\Demo take 4.mkv' 13.9 1; New-Demo 'Projects\api\target\release\deps.bin' 6.2 1; New-Demo 'Users\Sam\Downloads\Course videos.zip' 8.4 2
  Remove-Item -LiteralPath "$Demo\Backups\Phone.tar.gz"
  Start-App 600773000000
  Start-Scan; Save-Picture 'map'
  Invoke-Named 'Treemap'; Save-Picture 'treemap'
  Invoke-Named 'Sunburst'
  Invoke-Named 'Overview' 'TabItem'; Save-Picture 'overview'
  Invoke-Named 'Files*' 'TabItem'; Save-Picture 'files'
  $search = Get-Named 'Search*' 'Edit'; $search.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue('Demo take'); Start-Sleep -Milliseconds 600
  Invoke-Named 'Select Demo take 2.mkv*'; Invoke-Named 'Select Demo take 3.mkv*'; Save-Picture 'cleanup'
  Invoke-Named 'Folders*' 'TabItem'; Save-Picture 'folders'
  Invoke-Named 'Applications*' 'TabItem'; Save-Picture 'applications'
  Invoke-Named 'Explained*' 'TabItem'; Invoke-Named '*Docker disk*'; Save-Picture 'explained'
  Invoke-Named 'Settings' 'Button'; Invoke-Named 'Look' 'TabItem'; Save-Picture 'settings'
  Stop-App
} finally {
  if ($app -and -not $app.HasExited) { $app.Kill(); $app.WaitForExit() }
  if (Test-Path $Demo) { Remove-Item -Recurse -Force -LiteralPath $Demo }
  if (Test-Path $data) { Remove-Item -Recurse -Force -LiteralPath $data }
}
