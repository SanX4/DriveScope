# Uses the real window as a person would, on a folder made for it, and checks what it shows and does: scanning, the maps,
# the lists, cleanup (nothing real goes to the Recycle Bin), export, settings, and updating itself from a stand-in for GitHub.
#   cargo build --release -p drivescope-app --features verify-hooks
#   powershell -ExecutionPolicy Bypass -File test\verify-app.ps1
# -Part use or -Part update runs one half. Your own settings and history are not touched.
param([string]$Exe,[ValidateSet('all','use','update')][string]$Part='all',[string]$Pictures)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'window.ps1')
if(!$Exe) {$Exe=Join-Path $PSScriptRoot '..\target\release\DriveScope.exe'}
$Exe=(Resolve-Path $Exe).Path
$version=[regex]::Match((Get-Content -Raw (Join-Path $PSScriptRoot '..\crates\drivescope-app\Cargo.toml')),'(?m)^version = "(.+)"').Groups[1].Value
$base=Join-Path ([IO.Path]::GetTempPath()) "drivescope-check-$PID"
# Outside the temporary folder, where DriveScope protects every file.
$drive=Join-Path $env:SystemDrive "DriveScope-check-$PID"
$failed=0;$apps=@();$server=$null
function Check($Ok,[string]$What) {if($Ok) {"PASS: $What"} else {$script:failed++;"FAIL: $What";if($Pictures) {Save-Picture "$Pictures\failed-$failed.png"}}}
function Shows([string]$Like,[int]$Seconds=5) {Wait-Name $Like $Seconds}
function Open-App([string]$File) {$p=Start-Process $File -PassThru;$null=$p.Handle;$script:apps+=$p;Catch-Window $p 1280 820;$script:app=$p}
function Close-App {[void]$app.CloseMainWindow();if(!$app.WaitForExit(8000)) {throw 'The window did not close.'}}
function New-File([string]$Path,[long]$Size) {
  $file="$drive\$Path";New-Item -ItemType Directory -Path (Split-Path $file) -Force | Out-Null
  $f=[IO.File]::Create($file);$f.Close();fsutil sparse setflag $file | Out-Null
  $f=[IO.File]::OpenWrite($file);$f.SetLength($Size);$f.Close()
}
if($Pictures) {New-Item -ItemType Directory -Path $Pictures -Force | Out-Null}
New-Item -ItemType Directory -Path "$base\data","$drive" -Force | Out-Null
$env:DRIVESCOPE_DATA_DIR="$base\data";$env:DRIVESCOPE_TEST_ROOT="$drive"
try {
  if($Part -ne 'update') {
    '--- Using it'
    New-File 'Videos\Trip\Harbour.mp4' 900MB;New-File 'Videos\Coast.mkv' 700MB;New-File 'Backups\Laptop.zip' 500MB;New-File 'Work\report.pdf' 3MB
    $csv="$base\files.csv";$seen="$base\seen.json"
    $env:DRIVESCOPE_TEST_SEEN=$seen
    $env:DRIVESCOPE_TEST_SCRIPT=(@{saves=@($csv);confirms=@($false,$true);recycle='delete'} | ConvertTo-Json -Compress)
    [IO.File]::WriteAllText("$base\data\view-settings.json","{`"version`":`"$version`",`"updates`":false}")
    Open-App $Exe
    Press 'Full scan*';Press 'Scan drive' 'Button'
    Check (Shows 'Scan complete*' 20) 'A full scan ends'
    foreach($tab in 'Map','Overview','Files','Folders','Applications','Drivers','Explained') {Press "$tab*" 'TabItem';Check (!$app.HasExited -and @(Get-Names).Count -gt 15) "The tab $tab opens"}
    Press 'Map*' 'TabItem';Check (Shows 'Sunburst map of*') 'The sunburst is described for screen readers'
    Check (Shows '*Videos*1.6 GB*') 'The folder on the map has its size'
    Press 'Treemap';Check (Shows 'Folder map of*') 'The treemap replaces it'
    Press 'Files*' 'TabItem'
    Check ((Shows '*Harbour.mp4*') -and (Shows '*Laptop.zip*') -and !(@(Get-Names) -like '*report.pdf*')) 'Files over 200 MB are listed, smaller ones are not'
    Write-Into 'Search*' 'coast';Check ((Shows '*Coast.mkv*') -and !(@(Get-Names) -like '*Harbour.mp4*')) 'Search narrows the list'
    Press 'Export view CSV' 'Button';Start-Sleep -Milliseconds 700
    Check ((Test-Path $csv) -and (Get-Content -Raw $csv) -match 'Coast\.mkv' -and (Get-Content -Raw $csv) -notmatch 'Harbour') 'Export writes the rows on view'
    Press 'Select Coast.mkv*';Press 'Move to Recycle Bin*' 'Button';Start-Sleep -Seconds 1
    Check (Test-Path "$drive\Videos\Coast.mkv") 'Answering no keeps the file'
    Press 'Move to Recycle Bin*' 'Button';Check (Shows 'Done' 10) 'Answering yes shows a report'
    Check (!(Test-Path "$drive\Videos\Coast.mkv") -and (Test-Path "$drive\Videos\Trip\Harbour.mp4") -and (Test-Path "$drive\Backups\Laptop.zip")) 'Only the chosen file is gone'
    Check ((Get-Content -Raw "$base\data\cleanup-journal.jsonl") -match 'Coast') 'It is written in the cleanup log'
    Press 'Done' 'Button'
    Press 'Settings' 'Button'
    foreach($page in 'Look','History and data','Updates','Scanning') {
      Press $page 'TabItem'
      foreach($size in @(620,520),@(1000,640),@(1280,820)) {[void][Win]::SetWindowPos($window,[IntPtr]::Zero,$place.X+40,$place.Y+40,$size[0],$size[1],0x14);Start-Sleep -Milliseconds 120;if($Pictures) {Save-Picture "$Pictures\settings-$page-$($size[0]).png"}}
      Check (!$app.HasExited -and @(Get-Names).Count -gt 8) "Settings, ${page}: opens and follows the window"
    }
    Press 'Look' 'TabItem';Press 'Less movement*';Start-Sleep -Milliseconds 700
    Close-App;Check ($app.ExitCode -eq 0) 'It closes as usual'
    $said=Get-Content -Raw $seen | ConvertFrom-Json
    Check (@($said.confirms).Count -eq 2 -and @($said.recycled).Count -eq 1) 'Every cleanup was asked about first'
    Remove-Item Env:DRIVESCOPE_TEST_SCRIPT,Env:DRIVESCOPE_TEST_SEEN
    Open-App $Exe
    Check ((Shows 'Folder map*' 1) -or (Get-Content -Raw "$base\data\view-settings.json") -match '"map":\s*"treemap"') 'The map style is remembered'
    Press 'Full scan*';Press 'Scan drive' 'Button';[void](Shows 'Scan complete*' 20);Press 'Overview*' 'TabItem'
    Check ((Shows '*less*' 3) -or (Get-Content -Raw "$base\data\scan-history.json").Length -gt 200) 'The second scan is compared with the first'
    Close-App
  }
  if($Part -ne 'use') {
    '--- Updating itself'
    New-Item -ItemType Directory -Path "$base\portable","$base\installed","$base\update-data" | Out-Null
    $env:DRIVESCOPE_DATA_DIR="$base\update-data"
    # A stand-in for GitHub on this computer.
    Add-Type -ReferencedAssemblies System.Core @"
using System; using System.IO; using System.Net; using System.Net.Sockets; using System.Security.Cryptography; using System.Text; using System.Threading;
public class Releases {
 TcpListener l = new TcpListener(IPAddress.Loopback, 0); public byte[] File; public bool Spoil; public int Asked; public string At;
 public Releases() { l.Start(); At = "http://127.0.0.1:" + ((IPEndPoint)l.LocalEndpoint).Port; Thread t = new Thread(Run); t.IsBackground = true; t.Start(); }
 public void Stop() { l.Stop(); }
 void Run() { try { while (true) { TcpClient c = l.AcceptTcpClient(); ThreadPool.QueueUserWorkItem(delegate { try { One(c); } catch (Exception) { } finally { c.Close(); } }); } } catch (Exception) { } }
 string Asset(string kind, string sha) { string n = "DriveScope-9.0.0-" + kind + ".exe"; return "{\"name\":\"" + n + "\",\"size\":" + File.Length + ",\"digest\":\"sha256:" + sha + "\",\"browser_download_url\":\"" + At + "/v9.0.0/" + n + "\"}"; }
 void One(TcpClient c) { NetworkStream s = c.GetStream(); StreamReader r = new StreamReader(s); string first = r.ReadLine(); string line; while (!string.IsNullOrEmpty(line = r.ReadLine())) { }
  Interlocked.Increment(ref Asked); byte[] body; string type = "application/json";
  if (first.Contains(".exe ")) { body = File; type = "application/octet-stream"; }
  else { string sha; using (SHA256 h = SHA256.Create()) sha = BitConverter.ToString(h.ComputeHash(Spoil ? new byte[1] : File)).Replace("-", "").ToLower(); body = Encoding.UTF8.GetBytes("{\"tag_name\":\"v9.0.0\",\"body\":\"## Added\\n- **A new thing.** It helps.\\n\",\"assets\":[" + Asset("Setup", sha) + "," + Asset("Portable", sha) + "]}"); }
  byte[] head = Encoding.ASCII.GetBytes("HTTP/1.1 200 OK\r\nContent-Type: " + type + "\r\nContent-Length: " + body.Length + "\r\nConnection: close\r\n\r\n"); s.Write(head, 0, head.Length); s.Write(body, 0, body.Length); s.Flush(); }
}
"@
    $server=New-Object Releases;$env:DRIVESCOPE_TEST_UPDATE=$server.At
    $settings="$base\update-data\view-settings.json"
    # The portable program replaces itself.
    $mine="$base\portable\DriveScope-$version-Portable.exe";Copy-Item $Exe $mine
    $server.File=[IO.File]::ReadAllBytes($Exe)+[byte[]](1,2,3);$server.Spoil=$true
    [IO.File]::WriteAllText($settings,'{"version":"1.7.0"}')
    Open-App $mine
    Check (Shows "DriveScope $version" 8) "What's new opens after an update"
    Press 'Close' 'Button';Check (Shows 'New version 9.0.0') 'A note names the new version'
    Press 'Update now' 'Button';Check (Shows '*does not match its checksum*' 10) 'A download with a wrong checksum is refused'
    Check ((Get-FileHash $mine).Hash -eq (Get-FileHash $Exe).Hash) 'and the program is as it was'
    $server.Spoil=$false;Press 'Try again' 'Button'
    Check ($app.WaitForExit(20000)) 'With the right one the old copy closes'
    foreach($i in 1..100) {$next=Get-Process | Where-Object {$_.Path -eq $mine -and $_.Id -ne $app.Id} | Select-Object -First 1;if($next) {break};Start-Sleep -Milliseconds 100}
    Check ($null -ne $next -and (Get-Item $mine).Length -eq $server.File.Length) 'and the new one opens, under the same name'
    if($next) {$apps+=$next;Catch-Window $next;Start-Sleep -Seconds 1;Check (@(Get-ChildItem "$base\portable").Count -eq 1) 'Nothing is left beside it';Stop-Process -Id $next.Id -Force;$next.WaitForExit()}

    # The installed program hands over to setup.
    $mine="$base\installed\DriveScope.exe";Copy-Item $Exe $mine;Set-Content "$base\installed\uninstall.exe" 'x'
    Add-Type -OutputAssembly "$base\setup.exe" -OutputType ConsoleApplication -TypeDefinition 'class P { static void Main(string[] a) { System.IO.File.WriteAllText(System.Environment.GetEnvironmentVariable("DS_SETUP_SAID"), System.Reflection.Assembly.GetExecutingAssembly().Location + "|" + string.Join(" ", a)); } }'
    $env:DS_SETUP_SAID="$base\said.txt";$server.File=[IO.File]::ReadAllBytes("$base\setup.exe")
    [IO.File]::WriteAllText($settings,"{`"version`":`"$version`"}")
    Open-App $mine
    Check ((Shows 'New version 9.0.0' 8) -and !(@(Get-Names) -contains "DriveScope $version")) "What's new stays away when this version was used before"
    Press 'Update now' 'Button';Check ($app.WaitForExit(20000)) 'The installed program closes for its setup'
    foreach($i in 1..50) {if(Test-Path "$base\said.txt") {break};Start-Sleep -Milliseconds 100};Start-Sleep -Milliseconds 200
    Check ((Get-Content -Raw "$base\said.txt") -eq "$base\update-data\update\DriveScope-9.0.0-Setup.exe|/P /R /UPDATE") 'Setup was started with the right words'
    Open-App $mine;Start-Sleep -Seconds 2
    Check (!(Test-Path "$base\update-data\update")) 'The next start clears the download away'
    Press 'Settings' 'Button';Press 'Updates' 'TabItem';Press 'Look for new versions*';Start-Sleep -Seconds 1
    Close-App;$asked=$server.Asked
    Open-App $mine;Start-Sleep -Seconds 2
    Check ($server.Asked -eq $asked) 'Turned off, it asks nobody'
    Close-App
  }
} finally {
  foreach($p in $apps) {if(!$p.HasExited) {Stop-Process -Id $p.Id -Force;$p.WaitForExit()}}
  if($server) {$server.Stop()}
  Remove-Item -LiteralPath $base,$drive -Recurse -Force -ErrorAction SilentlyContinue
}
if($failed) {throw "$failed checks failed."}
'The app passed every check.'
