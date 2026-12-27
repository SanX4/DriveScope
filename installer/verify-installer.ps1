# Installs, updates, moves and removes DriveScope in a disposable folder, and checks that setup never closes a running
# app, never touches other files and keeps the app data.
#   powershell -ExecutionPolicy Bypass -File installer\verify-installer.ps1 -Folder release
# Run that on an account without DriveScope (GitHub's checks do), because it adds and removes its shortcuts. To test
# beside an installed DriveScope, build a setup program with another name and give the same name here:
#   installer\build.ps1 -Out <folder> -Exe <test build> -Id DriveScopeTest
#   installer\verify-installer.ps1 -Folder <folder> -Id DriveScopeTest
# -Earlier takes setup programs of older versions; each is installed first and then replaced.
param([Parameter(Mandatory=$true)][string]$Folder,[string]$Id='DriveScope',[string[]]$Earlier=@())
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot '..\test\window.ps1')
$version=[regex]::Match((Get-Content -Raw (Join-Path $PSScriptRoot '..\crates\drivescope-app\Cargo.toml')),'(?m)^version = "(.+)"').Groups[1].Value
$setup=(Resolve-Path (Join-Path $Folder "DriveScope-$version-Setup.exe")).Path
$portable=(Resolve-Path (Join-Path $Folder "DriveScope-$version-Portable.exe")).Path
$real=$Id -eq 'DriveScope'
$base=Join-Path ([IO.Path]::GetTempPath()) ('drivescope-setup-test-'+[guid]::NewGuid().ToString('N').Substring(0,8))
$main=Join-Path $base 'one\DriveScope'
$list='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$key="$list\$Id"
$oldKey="$list\7292fbac-2643-50a2-9a33-841e1ed48ed3"
$desktop=Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) "$Id.lnk"
$start=Join-Path ([Environment]::GetFolderPath('Programs')) "$Id.lnk"
function Must($Condition,[string]$Message) {if(!$Condition) {throw "FAIL: $Message"};Write-Output "PASS: $Message"}
function Run([string]$File,[string[]]$Arguments) {
  $p=Start-Process -FilePath $File -ArgumentList $Arguments -PassThru
  $null=$p.Handle
  if(!$p.WaitForExit(90000)) {$p.Kill();throw "$File did not end"}
  return $p.ExitCode
}
function Install([string]$Into,[string[]]$Extra=@()) {return Run $setup (@('/S')+$Extra+@("/D=$Into"))}
# _?= makes the uninstaller run in place, so its exit code and the end of its work can be waited for.
function Uninstall([string]$From) {return Run (Join-Path $From 'uninstall.exe') @('/S',"_?=$From")}
# As Windows does it: the uninstaller goes on in a copy of itself, so its folder can go as well.
function Remove-All([string]$From) {
  $null=Run (Join-Path $From 'uninstall.exe') @('/S')
  foreach($i in 1..120) {if(!(Test-Path -LiteralPath $key) -and !(Test-Path -LiteralPath (Join-Path $From 'uninstall.exe'))) {Start-Sleep -Milliseconds 300;return $true};Start-Sleep -Milliseconds 250}
  return $false
}
function Open-App([string]$Exe) {$p=Start-Process -FilePath $Exe -PassThru;$null=$p.Handle;Catch-Window $p;$p}
function Close-App($p) {if($p -and !$p.HasExited) {Stop-Process -Id $p.Id -Force;$p.WaitForExit()}}

if((Test-Path $key) -or (Test-Path -LiteralPath $start) -or (Test-Path -LiteralPath $desktop) -or ($real -and (Test-Path $oldKey))) {throw "$Id is already installed here. This test would replace it."}
if($real -and (Get-Process -Name DriveScope -ErrorAction SilentlyContinue)) {throw 'Close DriveScope before running this test.'}
$appData=if($real) {Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'DriveScope'} else {Join-Path $base 'data'}
if(!$real) {$env:DRIVESCOPE_DATA_DIR=$appData}
$madeAppData=!(Test-Path -LiteralPath $appData)
New-Item -ItemType Directory -Path $main,$appData -Force | Out-Null
$kept=Join-Path $appData 'setup-test.txt'
Set-Content -LiteralPath $kept -Value 'Saved settings survive.' -NoNewline
$app=$null
try {
  '--- Which folder'
  $other=Join-Path $main 'other.txt'
  Set-Content -LiteralPath $other -Value 'Keep this file.' -NoNewline
  Must ((Install $main) -eq 2) 'A folder with other files in it is refused'
  Must ((Get-Content -Raw -LiteralPath $other) -eq 'Keep this file.' -and @(Get-ChildItem -LiteralPath $main).Count -eq 1) 'and left as it was'
  Remove-Item -LiteralPath $other
  $system=Join-Path $env:SystemRoot 'System32\DriveScopeSetupTest'
  if(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')) {'skipped: an administrator may write anywhere'}
  else {Must ((Install $system) -eq 2 -and !(Test-Path $system)) 'A folder this account may not write to is refused'}

  '--- Installing'
  Must ((Install $main) -eq 0) 'It installs in the folder that was chosen'
  $exe=Join-Path $main 'DriveScope.exe'
  foreach($name in 'DriveScope.exe','uninstall.exe','LICENSE','NOTICE','THIRD-PARTY-LICENSES.txt','README.txt') {Must (Test-Path (Join-Path $main $name)) "Installed: $name"}
  $entry=Get-ItemProperty $key
  Must ($entry.DisplayVersion -eq $version -and $entry.InstallLocation -eq "`"$main`"" -and $entry.EstimatedSize -gt 5000) 'Windows lists it with its version, folder and size'
  Must ((Test-Path -LiteralPath $start) -and (Test-Path -LiteralPath $desktop)) 'Both shortcuts are there'
  Must ((New-Object -ComObject WScript.Shell).CreateShortcut($start).TargetPath -eq $exe) 'and open the installed program'

  '--- While an AI assistant uses it'
  $start1=New-Object Diagnostics.ProcessStartInfo $exe,'--mcp' -Property @{UseShellExecute=$false;RedirectStandardInput=$true;RedirectStandardOutput=$true}
  $app=[Diagnostics.Process]::Start($start1)
  $app.StandardInput.WriteLine('{"jsonrpc":"2.0","id":1,"method":"ping"}');$app.StandardInput.Flush()
  Must ($app.StandardOutput.ReadLine() -eq '{"id":1,"jsonrpc":"2.0","result":{}}') 'The installed program answers an assistant'
  Must ((Install $main) -eq 0 -and $app.WaitForExit(5000)) 'Setup ends that copy and installs'
  $app=$null

  '--- While DriveScope is open'
  $app=Open-App $exe
  if($real) {$second=Start-Process -FilePath $exe -PassThru;Must ($second.WaitForExit(10000)) 'A second launch ends by itself'}
  Must ((Install $main) -eq 2) 'Setup refuses to replace it'
  Must ((Uninstall $main) -eq 2) 'and so does the uninstaller'
  Must (!$app.HasExited -and (Test-Path $exe) -and (Test-Path $key)) 'It is still open and installed'
  # What DriveScope does to update itself: it starts setup, and closes a moment later.
  $update=Start-Process -FilePath $setup -ArgumentList '/P','/R','/UPDATE' -PassThru;$null=$update.Handle
  Start-Sleep -Seconds 3
  Must (!$update.HasExited -and !$app.HasExited) 'An update waits for it to close'
  Close-App $app;$app=$null
  Must ($update.WaitForExit(60000) -and $update.ExitCode -eq 0) 'then installs'
  foreach($i in 1..60) {$app=Get-Process -Name DriveScope -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq $exe} | Select-Object -First 1;if($app) {break};Start-Sleep -Milliseconds 250}
  Must ($null -ne $app) 'and opens it again, from the same folder'
  Catch-Window $app;Close-App $app;$app=$null

  '--- Again, elsewhere, and away'
  Set-Content -LiteralPath $other -Value 'Keep this file.' -NoNewline
  Remove-Item -LiteralPath $desktop
  Must ((Run $setup @('/S')) -eq 0 -and (Get-ItemProperty $key).InstallLocation -eq "`"$main`"") 'Without a folder, setup uses the one it is in'
  Must ((Test-Path -LiteralPath $start) -and !(Test-Path -LiteralPath $desktop)) 'A shortcut that was deleted stays away'
  $moved=Join-Path $base 'two words\DriveScope'
  Must ((Install $moved) -eq 0 -and (Test-Path (Join-Path $moved 'DriveScope.exe'))) 'It moves to another folder'
  Must (!(Test-Path $exe) -and !(Test-Path (Join-Path $main 'uninstall.exe')) -and (Test-Path -LiteralPath $other)) 'The old folder keeps only the other files'
  Must ((New-Object -ComObject WScript.Shell).CreateShortcut($start).TargetPath -eq (Join-Path $moved 'DriveScope.exe')) 'The shortcut follows'
  New-Item -ItemType Directory -Path (Join-Path $moved 'mine') | Out-Null
  $nested=Join-Path $moved 'mine\notes.txt';Set-Content -LiteralPath $nested -Value 'Keep.' -NoNewline
  Must ((Remove-All $moved) -and !(Test-Path (Join-Path $moved 'DriveScope.exe'))) 'It uninstalls'
  Must ((Test-Path -LiteralPath $nested) -and (Test-Path -LiteralPath $kept)) 'Other files and the app data stay'
  Must (!(Test-Path $key) -and !(Test-Path -LiteralPath $start) -and !(Test-Path -LiteralPath $desktop)) 'Its registration and shortcuts are gone'
  $quiet=Join-Path $base 'quiet\DriveScope'
  Must ((Install $quiet @('/NS')) -eq 0 -and !(Test-Path -LiteralPath $start) -and !(Test-Path -LiteralPath $desktop)) '/NS makes no shortcuts'
  # A shortcut with this name that opens something else belongs to somebody else.
  $link=(New-Object -ComObject WScript.Shell).CreateShortcut($desktop);$link.TargetPath="$env:SystemRoot\notepad.exe";$link.Save()
  Must ((Uninstall $quiet) -eq 0 -and (Test-Path -LiteralPath $desktop)) 'A shortcut to another program is left alone'
  Remove-Item -LiteralPath $desktop

  foreach($old in $Earlier) {
    "--- From $(Split-Path $old -Leaf)"
    $was=Join-Path $base "was $([array]::IndexOf($Earlier,$old))\DriveScope"
    Must ((Run $old @('/S',"/D=$was")) -eq 0) 'The earlier version installs'
    $electron=Test-Path $oldKey
    if($electron) {$into=Join-Path $base 'after\DriveScope';$code=Install $into} else {$into=$was;$code=Run $setup @('/S')}
    Must ($code -eq 0 -and (Get-Item (Join-Path $into 'DriveScope.exe')).VersionInfo.ProductVersion -eq $version) 'Setup replaces it'
    Must (!(Test-Path $oldKey) -and @(Get-ItemProperty "$list\*" | Where-Object {$_.DisplayName -like 'DriveScope*'}).Count -eq 1) 'Windows lists DriveScope once'
    if($electron) {Must (!(Test-Path (Join-Path $was 'resources\app.asar'))) 'The files of the earlier version are gone'}
    Must ((Test-Path -LiteralPath $kept) -and (Test-Path -LiteralPath $start)) 'The app data and the shortcut are there'
    Must ((Remove-All $into) -and !(Test-Path $into)) 'It uninstalls, and its folder is gone'
  }

  '--- The portable program'
  $app=Open-App $portable
  Must (!$app.HasExited) 'It opens on its own'
  Close-App $app;$app=$null
  'Setup passed every check.'
} finally {
  Close-App $app
  foreach($file in Get-ChildItem -LiteralPath $base -Recurse -Filter 'uninstall.exe' -ErrorAction SilentlyContinue) {try {$null=Uninstall $file.DirectoryName} catch {}}
  Remove-Item -LiteralPath $base -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $kept -ErrorAction SilentlyContinue
  if($real -and $madeAppData -and (Test-Path -LiteralPath $appData)) {Remove-Item -LiteralPath $appData -Recurse}
}
