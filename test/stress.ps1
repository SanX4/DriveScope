# Handles the window roughly and looks for trouble: hundreds of fast size changes, moves in all directions, jumps between
# the tabs meanwhile, minimising and maximising, also in the middle of a scan. Takes about a minute.
#   cargo build --release -p drivescope-app --features verify-hooks
#   powershell -ExecutionPolicy Bypass -File test\stress.ps1
# -Limit is the longest a size change may take, in milliseconds. -Pictures <folder> keeps what the window looked like at each size. Your own settings and history are not touched.
param([string]$Exe,[string]$Root,[string]$Pictures,[int]$Limit=100)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'window.ps1')
if(!$Exe) {$Exe=Join-Path $PSScriptRoot '..\target\release\DriveScope.exe'}
if(!$Root) {$Root=$env:SystemRoot}
$Exe=(Resolve-Path $Exe).Path
Add-Type @"
using System; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices; using System.Collections.Generic;
public class Rough {
 [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
 [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
 [DllImport("user32.dll")] static extern int GetGuiResources(IntPtr p, int f);
 [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
 [StructLayout(LayoutKind.Sequential)] struct R { public int L, T, Rt, B; }
 [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out R r);
 public static List<double> Times = new List<double>(); public static int Hangs;
 static bool Answers(IntPtr h) { IntPtr r; return SendMessageTimeout(h, 0, IntPtr.Zero, IntPtr.Zero, 2, 3000, out r) != IntPtr.Zero; }
 static void Say(IntPtr h, uint m) { IntPtr r; SendMessageTimeout(h, m, IntPtr.Zero, IntPtr.Zero, 2, 3000, out r); }
 // One pull at a corner or edge, or one drag of the title bar, as Windows reports them.
 public static void Pull(IntPtr h, int x, int y, int w, int t, int x2, int y2, int w2, int t2, int steps, int pause) {
  Say(h, 0x231);
  for (int i = 1; i <= steps; i++) { Stopwatch s = Stopwatch.StartNew();
   SetWindowPos(h, IntPtr.Zero, x + (x2 - x) * i / steps, y + (y2 - y) * i / steps, w + (w2 - w) * i / steps, t + (t2 - t) * i / steps, 0x14);
   if (!Answers(h)) Hangs++;
   Times.Add(s.Elapsed.TotalMilliseconds); System.Threading.Thread.Sleep(pause); }
  Say(h, 0x232);
 }
 public static bool Alive(IntPtr h) { return Answers(h); }
 public static int Objects(Process p) { return GetGuiResources(p.Handle, 0) + GetGuiResources(p.Handle, 1); }
 public static Bitmap Shot(IntPtr h) { R r; GetClientRect(h, out r); Bitmap b = new Bitmap(Math.Max(1, r.Rt), Math.Max(1, r.B), PixelFormat.Format32bppRgb); using (Graphics g = Graphics.FromImage(b)) { IntPtr dc = g.GetHdc(); PrintWindow(h, dc, 3); g.ReleaseHdc(dc); } return b; }
 // How much of two pictures differs, in percent; 100 when the sizes differ.
 public static double Differs(Bitmap a, Bitmap b) { if (a.Size != b.Size) return 100; int[] p = Raw(a), q = Raw(b); int n = 0; for (int i = 0; i < p.Length; i++) { int u = p[i], v = q[i]; if (Math.Abs((u & 255) - (v & 255)) + Math.Abs((u >> 8 & 255) - (v >> 8 & 255)) + Math.Abs((u >> 16 & 255) - (v >> 16 & 255)) > 24) n++; } return 100.0 * n / p.Length; }
 static int[] Raw(Bitmap b) { BitmapData d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppRgb); int[] o = new int[b.Width * b.Height]; Marshal.Copy(d.Scan0, o, 0, o.Length); b.UnlockBits(d); return o; }
}
"@ -ReferencedAssemblies System.Drawing
$failed=0
function Check($Ok,[string]$What) {if($Ok) {"PASS: $What"} else {$script:failed++;"FAIL: $What"}}
$data=Join-Path ([IO.Path]::GetTempPath()) "drivescope-stress-$PID"
New-Item -ItemType Directory -Path $data | Out-Null
$version=[regex]::Match((Get-Content -Raw (Join-Path $PSScriptRoot '..\crates\drivescope-app\Cargo.toml')),'(?m)^version = "(.+)"').Groups[1].Value
[IO.File]::WriteAllText("$data\view-settings.json","{`"version`":`"$version`",`"updates`":false}")
$env:DRIVESCOPE_DATA_DIR=$data;$env:DRIVESCOPE_TEST_ROOT=$Root
if($Pictures) {New-Item -ItemType Directory -Path $Pictures -Force | Out-Null}
$x=$place.X;$y=$place.Y;$w=$place.Width;$t=$place.Height
$clock=[Diagnostics.Stopwatch]::StartNew();$app=$null
$tabs='Map*','Overview*','Files*','Folders*','Applications*','Explained*'
try {
  $app=Start-Process $Exe -PassThru;$null=$app.Handle
  Catch-Window $app 1200 780
  $h=$window
  Press 'Full scan*';Press 'Scan drive' 'Button'
  # During the scan: pull, drag, and change tabs.
  $during=0
  do {
    $during++
    Press "$($tabs[$during%5])" 'TabItem'
    [Rough]::Pull($h,$x,$y,1200,780,($x+$w-900),($y+$t-660),900,660,25,4)
    [Rough]::Pull($h,($x+$w-900),($y+$t-660),900,660,$x,$y,1200,780,25,4)
    $busy=@(Get-Names) -contains 'Stop scan'
  } while($busy -and $during -lt 40)
  Check ([Rough]::Alive($h) -and !$app.HasExited -and $during -gt 1) "Pulled about while a scan runs ($during rounds)"
  # On a slow disk it goes on after the last round. What follows needs its result.
  Check (Wait-Name 'Scan complete*' 240) 'The scan ends as it should'
  $tabs=@(Get-Parts | Where-Object {$_.Current.ControlType.ProgrammaticName -eq 'ControlType.TabItem'} | ForEach-Object {$_.Current.Name -replace ',.*'} | Select-Object -Unique)
  "  tabs: $($tabs -join ', ')"
  Start-Sleep -Seconds 1;$app.Refresh();$memory=$app.PrivateMemorySize64/1MB;$handles=$app.HandleCount;$objects=[Rough]::Objects($app);[Rough]::Times.Clear()

  # Each tab, pulled narrow, wide, low and high; then what is on screen must be what a rested window shows.
  $shapes=@(400,300),@(760,620),@(900,1000),@($w,640),@(1024,700),@($w,$t),@(1280,820)
  $worst=0;$turn=0
  foreach($tab in $tabs) {
    Press "$tab*" 'TabItem'
    $from=1280,820
    foreach($shape in $shapes) {
      [Rough]::Pull($h,$x,$y,$from[0],$from[1],($x+[Math]::Max(0,($w-$shape[0])*($turn%3)/2)),$y,$shape[0],$shape[1],14,3)
      [Rough]::Pull($h,($x+[Math]::Max(0,($w-$shape[0])*($turn%3)/2)),$y,$shape[0],$shape[1],$x,$y,$shape[0],$shape[1],4,3);$from=$shape;$turn++
      Start-Sleep -Milliseconds 450;$a1=[Rough]::Shot($h)
      [Rough]::Pull($h,$x,$y,$shape[0],$shape[1],$x,$y,($shape[0]+2),$shape[1],1,30);[Rough]::Pull($h,$x,$y,($shape[0]+2),$shape[1],$x,$y,$shape[0],$shape[1],1,30)
      Start-Sleep -Milliseconds 250;$b1=[Rough]::Shot($h);$d=[Rough]::Differs($a1,$b1)
      if($d -gt $worst) {$worst=$d;$where="$tab at $($shape -join ' x ')"}
      if($Pictures) {$a1.Save("$Pictures\$($tabs.IndexOf($tab)+1)-$tab-$($shape[0])x$($shape[1]).png")}
      $a1.Dispose();$b1.Dispose()
    }
  }
  Check ($worst -lt 1) ("After every pull each tab shows what a rested window shows (worst {0:N2} percent, {1})" -f $worst,$where)
  # Tabs in a hurry, without waiting for their animations, while the window moves up, down, left and right.
  foreach($i in 1..36) {
    $part=Get-Parts | Where-Object {$_.Current.Name -like "$($tabs[($i*5)%$tabs.Count])*" -and $_.Current.ControlType.ProgrammaticName -eq 'ControlType.TabItem'} | Select-Object -First 1
    $p=$null;if($part.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern,[ref]$p)) {$p.Invoke()} elseif($part.TryGetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern,[ref]$p)) {$p.Select()}
    [Rough]::Pull($h,($x+30*($i%4)),($y+20*($i%5)),1000,700,($x+$w-1000-30*($i%3)),($y+$t-700),(1000+($i%2)*200),700,8,2)
  }
  foreach($i in 1..8) {foreach($how in 7,4,3,9) {[void][Rough]::ShowWindow($h,$how);Start-Sleep -Milliseconds 60}}
  Check ([Rough]::Alive($h) -and !$app.HasExited) 'Tabs changed in a hurry, minimised and maximised'
  [Rough]::Pull($h,$x,$y,1200,780,$x,$y,1280,820,4,10);Press "$($tabs[0])*" 'TabItem';Start-Sleep -Seconds 2
  $app.Refresh();$sorted=[Rough]::Times | Sort-Object
  "  {0} steps: half within {1:N1} ms, 99 percent within {2:N1} ms, slowest {3:N1} ms" -f $sorted.Count,$sorted[[int]($sorted.Count*.5)],$sorted[[int]($sorted.Count*.99)],$sorted[-1]
  Check ([Rough]::Hangs -eq 0) 'The window always answered'
  Check ($sorted[[int]($sorted.Count*.99)] -lt $Limit) 'Size changes stay quick'
  $grown=$app.PrivateMemorySize64/1MB-$memory
  Check ($grown -lt 60) ("Memory stays level ({0:N0} MB, was {1:N0})" -f ($memory+$grown),$memory)
  Check ($app.HandleCount-$handles -lt 60 -and [Rough]::Objects($app)-$objects -lt 60) "Handles stay level ($($app.HandleCount) and $([Rough]::Objects($app)), were $handles and $objects)"
  [void]$app.CloseMainWindow()
  Check ($app.WaitForExit(8000) -and $app.ExitCode -eq 0) 'It closes as usual'
} finally {
  if($app -and !$app.HasExited) {Stop-Process -Id $app.Id -Force;$app.WaitForExit()}
  Remove-Item -LiteralPath $data -Recurse -Force -ErrorAction SilentlyContinue
}
"  took $([int]$clock.Elapsed.TotalSeconds) s"
if($failed) {throw "$failed checks failed."}
