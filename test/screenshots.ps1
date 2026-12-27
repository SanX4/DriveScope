# Takes the pictures in docs/images: the real program showing a made-up drive.
#   cargo build --release -p drivescope-app --features verify-hooks
#   powershell -ExecutionPolicy Bypass -File test/screenshots.ps1 -Demo F:\Data
# With -Film and the path of ffmpeg.exe it records the short film at the top of the README instead (no sound):
#   ... -Demo F:\Data -Film docs\video\drivescope.mp4 -Ffmpeg C:\path\to\ffmpeg.exe
# The files of the made-up drive are sparse, so they take no space. The folder must not exist; it is removed at the end.
# The window opens on the second monitor when there is one. Your own settings and history are not touched.
param([Parameter(Mandatory)][string]$Demo, [string]$Exe, [string]$Out, [string]$Film, [string]$Ffmpeg = 'ffmpeg')
$root = Resolve-Path "$PSScriptRoot\.."
if (-not $Exe) { $Exe = "$root\target\release\DriveScope.exe" }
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
if ($Film) { Add-Type -ReferencedAssemblies System.Drawing @"
using System; using System.Diagnostics; using System.Drawing; using System.Drawing.Drawing2D; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Threading;
// Photographs one window 30 times a second, draws a pointer on it and hands the pictures to ffmpeg. Nothing else on the screen is seen.
public class Rec {
 [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
 [StructLayout(LayoutKind.Sequential)] public struct Pt { public int X, Y; }
 [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
 [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out R r);
 [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref Pt p);
 [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
 static volatile bool on; static Thread th; static Stopwatch w = Stopwatch.StartNew(); static double fx, fy, tx, ty, t0, press = -9; static object gate = new object(); public static int Frames, Late; public static string Error;
 static double K() { double k = Math.Min(1, Math.Max(0, (w.Elapsed.TotalSeconds - t0) / .55)); return k < .5 ? 4 * k * k * k : 1 - Math.Pow(2 - 2 * k, 3) / 2; }
 public static void Go(IntPtr h, double sx, double sy) { Pt p = new Pt(); ClientToScreen(h, ref p); lock (gate) { double k = K(); fx += (tx - fx) * k; fy += (ty - fy) * k; tx = sx - p.X; ty = sy - p.Y; t0 = w.Elapsed.TotalSeconds; } }
 public static void Press() { press = w.Elapsed.TotalSeconds; }
 public static void Start(IntPtr h, string ffmpeg, string file) {
  R r; GetClientRect(h, out r); int W = r.Rt & ~1, H = r.B & ~1; fx = tx = W * .62; fy = ty = H * .6; on = true;
  ProcessStartInfo i = new ProcessStartInfo(ffmpeg, "-hide_banner -loglevel error -y -f rawvideo -pix_fmt bgra -s " + W + "x" + H + " -r 30 -i - -vf scale=out_color_matrix=bt709:out_range=tv,format=yuv420p -c:v libx264 -preset medium -crf 19 -colorspace bt709 -color_primaries bt709 -color_trc bt709 -movflags +faststart \"" + file + "\""); i.UseShellExecute = false; i.RedirectStandardInput = true; i.CreateNoWindow = true;
  Process f = Process.Start(i);
  th = new Thread(delegate() { try { SetThreadDpiAwarenessContext(new IntPtr(-4)); byte[] raw = new byte[W * H * 4]; double begin = w.Elapsed.TotalSeconds;
   using (Bitmap b = new Bitmap(W, H, PixelFormat.Format32bppRgb)) using (SolidBrush white = new SolidBrush(Color.White)) using (Pen edge = new Pen(Color.FromArgb(20, 22, 28), 1.6f)) {
    edge.LineJoin = LineJoin.Round;
    while (on) {
     using (Graphics g = Graphics.FromImage(b)) { IntPtr dc = g.GetHdc(); PrintWindow(h, dc, 3); g.ReleaseHdc(dc); double x, y; lock (gate) { double k = K(); x = fx + (tx - fx) * k; y = fy + (ty - fy) * k; }
      double q = w.Elapsed.TotalSeconds - press; g.SmoothingMode = SmoothingMode.AntiAlias;
      if (q < .4) { float s = (float)(8 + q * 60); using (SolidBrush ring = new SolidBrush(Color.FromArgb((int)(110 * (1 - q / .4)), 143, 168, 255))) g.FillEllipse(ring, (float)x - s, (float)y - s, 2 * s, 2 * s); }
      PointF[] a = { new PointF(0, 0), new PointF(0, 17), new PointF(3.9f, 13.4f), new PointF(6.6f, 19.6f), new PointF(9.3f, 18.4f), new PointF(6.6f, 12.4f), new PointF(12, 12) }; for (int j = 0; j < a.Length; j++) a[j] = new PointF((float)x + a[j].X * 1.4f, (float)y + a[j].Y * 1.4f); g.FillPolygon(white, a); g.DrawPolygon(edge, a); }
     BitmapData d = b.LockBits(new Rectangle(0, 0, W, H), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb); Marshal.Copy(d.Scan0, raw, 0, raw.Length); b.UnlockBits(d);
     int due = Math.Max(1, (int)((w.Elapsed.TotalSeconds - begin) * 30) + 1 - Frames); if (due > 1) Late += due - 1; for (int n = 0; n < due; n++) f.StandardInput.BaseStream.Write(raw, 0, raw.Length); Frames += due;
     double left = begin + Frames / 30.0 - w.Elapsed.TotalSeconds; if (left > 0) Thread.Sleep((int)(left * 1000)); } } } catch (Exception e) { Error = e.ToString(); } finally { f.StandardInput.Close(); f.WaitForExit(); } }); th.Start(); }
 public static void Stop() { on = false; if (th != null) th.Join(); }
}
"@ }
[void][W]::SetThreadDpiAwarenessContext([IntPtr](-4)); $m = [W]::Place()
$day = (Get-Date).Date.AddHours(10)
function New-Demo([string]$path, [double]$gb, [int]$age = 30) { [W]::Sparse("$Demo\$path", [long]($gb * 1GB), $day.AddDays(-$age)) }

$data = Join-Path ([IO.Path]::GetTempPath()) "drivescope-pictures-$PID"
$env:DRIVESCOPE_DATA_DIR = $data; $env:DRIVESCOPE_TEST_ROOT = $Demo
$app = $null; $filming = $false; $any = 'Button|TabItem|RadioButton|ListItem|CheckBox'
# What the film shows: the name of a control, its kind, and how long to look at the result
$FilmSteps = @(@('Users*', 'Button', 900), @($Demo, 'Button', 500), @('Treemap', $any, 900), @('Overview', 'TabItem', 1900), @('Files*', 'TabItem', 900), @('Select Laptop 2026-08.zip*', $any, 100), @('Select Album.zip*', $any, 1000), @('Explained*', 'TabItem', 700), @('*Docker disk*', $any, 1800))
try {
  New-Item -ItemType Directory $data | Out-Null
  # This version was used before, so the list of what is new stays away.
  [IO.File]::WriteAllText("$data\view-settings.json", '{"version":"' + [regex]::Match((Get-Content -Raw "$root\crates\drivescope-app\Cargo.toml"), '(?m)^version = "(.+)"').Groups[1].Value + '"}')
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
    if ($filming) { $b = $e.Current.BoundingRectangle; [Rec]::Go($h, $b.X + [Math]::Min($b.Width / 2, 420), $b.Y + $b.Height / 2); Start-Sleep -Milliseconds 650; [Rec]::Press() }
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
  if ($Film) {
    $Film = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Film); New-Item -ItemType Directory -Force (Split-Path $Film) | Out-Null
    Invoke-Named 'Full scan*'
    $filming = $true; [Rec]::Start($h, $Ffmpeg, $Film); Start-Sleep -Milliseconds 700
    Invoke-Named 'Scan drive' 'Button'; Start-Sleep -Milliseconds 1700
    foreach ($step in $FilmSteps) { Invoke-Named $step[0] $step[1]; Start-Sleep -Milliseconds $step[2] }
    [Rec]::Stop(); if ([Rec]::Error) { throw [Rec]::Error }
    "  $Film ($([Rec]::Frames) pictures, $([Rec]::Late) repeated)"; Stop-App; return
  }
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
  if ($filming) { [Rec]::Stop() }
  if ($app -and -not $app.HasExited) { $app.Kill(); $app.WaitForExit() }
  if (Test-Path $Demo) { Remove-Item -Recurse -Force -LiteralPath $Demo }
  if (Test-Path $data) { Remove-Item -Recurse -Force -LiteralPath $data }
}
