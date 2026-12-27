# What the checks of the real window share: finding it, moving it to the second monitor when there is one, reading it as a
# screen reader does, pressing its buttons and taking its picture. Load it with a dot: . test\window.ps1
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Drawing,System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public class Win {
 [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
}
"@
[void][Win]::SetThreadDpiAwarenessContext([IntPtr](-4))
$screens=[Windows.Forms.Screen]::AllScreens
$place=($screens | Sort-Object Primary | Select-Object -First 1).WorkingArea
$element=[Windows.Automation.AutomationElement];$everything=[Windows.Automation.Condition]::TrueCondition
# Waits for the window of a program, which becomes the one the functions below work on. Without a size it keeps its own.
function Catch-Window($Program,[int]$Width=0,[int]$Height=0) {
  foreach($i in 1..400) {
    $Program.Refresh()
    if($Program.HasExited) {throw 'The program closed at once.'}
    if($Program.MainWindowHandle -ne 0) {break}
    Start-Sleep -Milliseconds 25
  }
  Start-Sleep -Milliseconds 300;$Program.Refresh()
  $script:window=$Program.MainWindowHandle
  if($window -eq 0) {throw 'The program showed no window.'}
  $flags=0x14;if(!$Width) {$flags=0x15}
  [void][Win]::SetWindowPos($window,[IntPtr]::Zero,$place.X+40,$place.Y+40,$Width,$Height,$flags)
}
function Get-Parts {$element::FromHandle($window).FindAll('Descendants',$everything)}
function Get-Names {Get-Parts | ForEach-Object {$_.Current.Name} | Where-Object {$_}}
# Waits until something with this name is on screen.
function Wait-Name([string]$Like,[int]$Seconds=10) {
  $until=(Get-Date).AddSeconds($Seconds)
  do {if(@(Get-Names) -like $Like) {return $true};Start-Sleep -Milliseconds 150} while((Get-Date) -lt $until)
  return $false
}
function Find-Part([string]$Like,[string]$Kind) {
  foreach($i in 1..60) {
    $part=Get-Parts | Where-Object {$_.Current.Name -like $Like -and $_.Current.ControlType.ProgrammaticName -match $Kind -and $_.Current.IsEnabled} | Select-Object -First 1
    if($part) {return $part}
    Start-Sleep -Milliseconds 100
  }
  throw "Not on screen: $Like. It shows: $((Get-Names) -join '; ')"
}
function Press([string]$Like,[string]$Kind='Button|TabItem|CheckBox|RadioButton|ListItem') {
  $part=Find-Part $Like $Kind;$pattern=$null
  foreach($type in [Windows.Automation.InvokePattern],[Windows.Automation.TogglePattern],[Windows.Automation.SelectionItemPattern],[Windows.Automation.ExpandCollapsePattern]) {
    if($part.TryGetCurrentPattern($type::Pattern,[ref]$pattern)) {
      switch($type.Name) {'InvokePattern' {$pattern.Invoke()} 'TogglePattern' {$pattern.Toggle()} 'SelectionItemPattern' {$pattern.Select()} default {$pattern.Expand()}}
      Start-Sleep -Milliseconds 350
      return
    }
  }
  throw "Cannot be pressed: $Like"
}
function Write-Into([string]$Like,[string]$Text) {(Find-Part $Like 'Edit').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($Text);Start-Sleep -Milliseconds 500}
function Save-Picture([string]$File) {
  $r=New-Object Win+R;[void][Win]::GetWindowRect($window,[ref]$r)
  $b=New-Object Drawing.Bitmap(($r.Rt-$r.L),($r.B-$r.T));$g=[Drawing.Graphics]::FromImage($b);$dc=$g.GetHdc()
  [void][Win]::PrintWindow($window,$dc,2);$g.ReleaseHdc($dc);$b.Save($File);$g.Dispose();$b.Dispose()
}
