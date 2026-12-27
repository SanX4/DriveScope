# Install, reinstall and uninstall release\DriveScope-<version>-Setup.exe in a disposable folder, and check that it
# never ends a running app, never touches unrelated files and keeps the app data. With -OldSetup (a 1.6.1 or earlier
# Electron installer) it also checks the upgrade from that version. Per-user only; run it on a machine or account with
# no DriveScope installed (it creates and removes the Start menu and desktop shortcuts). -Native tests the two files
# of installer/package.js; with -TauriSetup it also checks that they replace an installed Tauri version.
param([string]$OldSetup,[switch]$Native,[string]$TauriSetup)
$ErrorActionPreference='Stop'
$testBase=Join-Path ([IO.Path]::GetTempPath()) ('drivescope-installer-test-'+[guid]::NewGuid().ToString('N'))
$testRoot=Join-Path $testBase 'DriveScope'
$version=(Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '..\package.json')|ConvertFrom-Json).version
$kind=if($Native) {''} else {'WebView2-'}
$setup=Join-Path $PSScriptRoot "..\release\DriveScope-$version-${kind}Setup.exe"
$portable=Join-Path $PSScriptRoot "..\release\DriveScope-$version-${kind}Portable.exe"
$uninstallKey='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\DriveScope'
$oldKey='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\7292fbac-2643-50a2-9a33-841e1ed48ed3'
$desktopLink=Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'DriveScope.lnk'
$startLink=Join-Path ([Environment]::GetFolderPath('Programs')) 'DriveScope.lnk'
function Check($Condition,[string]$Message) {if(!$Condition) {throw "FAIL: $Message"};Write-Output "PASS: $Message"}
function Run([string]$File,[string[]]$Arguments) {
  $p=Start-Process -FilePath $File -ArgumentList $Arguments -WindowStyle Hidden -Wait -PassThru
  return $p.ExitCode
}
function Install([string]$Into,[string[]]$Extra=@()) {return Run $setup (@('/S')+$Extra+@("/D=$Into"))}
# _?= makes the uninstaller run in place, so its exit code and the end of its work can be waited for.
function Uninstall([string]$From) {return Run (Join-Path $From 'uninstall.exe') @('/S',"_?=$From")}

if((Test-Path $uninstallKey) -or (Test-Path $oldKey)) {throw 'DriveScope is already installed here. This test would replace it; uninstall it first or use another account.'}
if(Get-Process -Name DriveScope -ErrorAction SilentlyContinue) {throw 'Close DriveScope before running this test.'}
New-Item -ItemType Directory -Path $testRoot -Force | Out-Null
$appData=Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'DriveScope'
$madeAppData=!(Test-Path -LiteralPath $appData)
New-Item -ItemType Directory -Path $appData -Force | Out-Null
$settingsSentinel=Join-Path $appData ('installer-sentinel-'+[guid]::NewGuid().ToString('N')+'.txt')
Set-Content -LiteralPath $settingsSentinel -Value 'Saved settings survive.' -NoNewline
$running=$null
try {
  $sentinel=Join-Path $testRoot 'unrelated-sentinel.txt'
  Set-Content -LiteralPath $sentinel -Value 'Preserve this unrelated file.' -NoNewline
  Check ((Install $testRoot) -eq 2) 'A nonempty unrelated destination is rejected'
  Check ((Get-Content -Raw -LiteralPath $sentinel) -eq 'Preserve this unrelated file.') 'The rejected install preserves files'
  Check (!(Test-Path (Join-Path $testRoot 'DriveScope.exe'))) 'The rejected install writes nothing'
  Remove-Item -LiteralPath $sentinel

  Check ((Install $testRoot) -eq 0) 'Clean per-user installation succeeds'
  $exe=Join-Path $testRoot 'DriveScope.exe'
  foreach($name in 'DriveScope.exe','uninstall.exe','LICENSE','NOTICE','THIRD-PARTY-LICENSES.txt') {Check (Test-Path (Join-Path $testRoot $name)) "Installed: $name"}
  if($Native) {Check (Test-Path (Join-Path $testRoot 'README.txt')) 'Installed: README.txt'}
  Check ((Get-ItemProperty $uninstallKey).DisplayVersion -eq $version) 'Windows uninstall registration has the correct version'
  Check (Test-Path -LiteralPath $startLink) 'Start menu shortcut is created'

  $running=Start-Process -FilePath $exe -PassThru
  Start-Sleep -Seconds 4
  Check (!$running.HasExited) 'The installed application starts'
  $second=Start-Process -FilePath $exe -PassThru
  Check ($second.WaitForExit(10000)) 'A second launch exits instead of creating another instance'
  Check ((Install $testRoot) -eq 2) 'Setup refuses to replace a running application'
  Check ((Uninstall $testRoot) -eq 2) 'Uninstall refuses while the application runs'
  Check (!$running.HasExited -and (Test-Path $exe)) 'The running application was neither closed nor removed'
  Stop-Process -Id $running.Id -Force; $running.WaitForExit(); $running=$null
  Start-Sleep -Seconds 2

  if($Native) {
    # What DriveScope does when it updates itself: it starts setup, and closes a moment later.
    $running=Start-Process -FilePath $exe -PassThru
    Start-Sleep -Seconds 4
    $update=Start-Process -FilePath $setup -ArgumentList '/P','/R','/UPDATE' -PassThru
    $null=$update.Handle
    Start-Sleep -Seconds 3
    Check (!$update.HasExited -and !$running.HasExited) 'An update waits for the running application'
    Stop-Process -Id $running.Id -Force; $running.WaitForExit(); $running=$null
    Check ($update.WaitForExit(60000) -and $update.ExitCode -eq 0) 'It installs once the application has closed'
    foreach($i in 1..40) {
      $running=Get-Process -Name DriveScope -ErrorAction SilentlyContinue | Where-Object {$_.Path -eq $exe} | Select-Object -First 1
      if($running) {break}
      Start-Sleep -Milliseconds 250
    }
    Check ($null -ne $running) 'It opens the application again, in the same folder'
    Stop-Process -Id $running.Id -Force; $running.WaitForExit(); $running=$null
    Start-Sleep -Seconds 2
  }

  Set-Content -LiteralPath $sentinel -Value 'Preserve this unrelated file.' -NoNewline
  New-Item -ItemType Directory -Path (Join-Path $testRoot 'personal-folder') | Out-Null
  $nested=Join-Path $testRoot 'personal-folder\notes.txt'
  Set-Content -LiteralPath $nested -Value 'Keep nested notes.' -NoNewline
  Check ((Install $testRoot) -eq 0) 'Reinstall over an existing installation succeeds'
  Check ((Uninstall $testRoot) -eq 0) 'Uninstall succeeds'
  Check (!(Test-Path $exe)) 'Uninstall removes the program'
  Check ((Test-Path -LiteralPath $sentinel) -and (Test-Path -LiteralPath $nested)) 'Uninstall preserves unrelated files'
  Check (Test-Path -LiteralPath $settingsSentinel) 'Application data survives uninstall'
  Check (!(Test-Path $uninstallKey)) 'Uninstall removes its Windows registration'
  Check (!(Test-Path -LiteralPath $startLink) -and !(Test-Path -LiteralPath $desktopLink)) 'Uninstall removes its shortcuts'

  $quiet=Join-Path $testBase 'no-shortcuts'
  Check ((Install $quiet @('/NS')) -eq 0) 'Installation without shortcuts succeeds'
  Check (!(Test-Path -LiteralPath $startLink) -and !(Test-Path -LiteralPath $desktopLink)) '/NS creates no shortcuts'
  Check ((Uninstall $quiet) -eq 0) 'It uninstalls'

  if($OldSetup) {
    $oldRoot=Join-Path $testBase 'old\DriveScope'
    Check ((Run $OldSetup @('/S',"/D=$oldRoot")) -eq 0) 'The earlier Electron version installs'
    Check (Test-Path $oldKey) 'It is registered'
    $newRoot=Join-Path $testBase 'new\DriveScope'
    Check ((Install $newRoot) -eq 0) 'Setup upgrades from the earlier version'
    Check (!(Test-Path $oldKey)) 'The earlier version is unregistered'
    Check (!(Test-Path (Join-Path $oldRoot 'resources\app.asar'))) 'The earlier program files are removed'
    Check (Test-Path (Join-Path $newRoot 'DriveScope.exe')) 'The new version is installed'
    Check (Test-Path -LiteralPath $settingsSentinel) 'Application data survives the upgrade'
    Check (Test-Path -LiteralPath $startLink) 'The Start menu shortcut now belongs to the new version'
    Check ((Uninstall $newRoot) -eq 0) 'The new version uninstalls'
  }

  if($TauriSetup) {
    $same=Join-Path $testBase 'same\DriveScope'
    Check ((Run $TauriSetup @('/S',"/D=$same")) -eq 0) 'The Tauri version installs'
    $before=(Get-FileHash (Join-Path $same 'DriveScope.exe')).Hash
    Check ((Install $same) -eq 0) 'Setup upgrades it in place'
    Check ((Get-FileHash (Join-Path $same 'DriveScope.exe')).Hash -ne $before) 'The program is the new one'
    Check (@(Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' | Where-Object {$_.DisplayName -eq 'DriveScope'}).Count -eq 1) 'Windows lists DriveScope once'
    Check (Test-Path -LiteralPath $settingsSentinel) 'Application data survives this upgrade'
    Check ((Uninstall $same) -eq 0) 'It uninstalls'
  }

  $running=Start-Process -FilePath $portable -PassThru
  Start-Sleep -Seconds 4
  Check (!$running.HasExited) 'The portable program starts on its own'
  Stop-Process -Id $running.Id -Force; $running.WaitForExit(); $running=$null
  Write-Output 'Installer lifecycle verification passed.'
} finally {
  if($running -and !$running.HasExited) {Stop-Process -Id $running.Id -Force}
  foreach($dir in $testRoot,(Join-Path $testBase 'no-shortcuts'),(Join-Path $testBase 'new\DriveScope'),(Join-Path $testBase 'same\DriveScope')) {
    if(Test-Path (Join-Path $dir 'uninstall.exe')) {try {Uninstall $dir | Out-Null} catch {}}
  }
  Start-Sleep -Seconds 2
  Remove-Item -LiteralPath $testBase -Recurse -Force -ErrorAction SilentlyContinue
  Remove-Item -LiteralPath $settingsSentinel -ErrorAction SilentlyContinue
  if($madeAppData -and !(Get-ChildItem -LiteralPath $appData -Force)) {Remove-Item -LiteralPath $appData}
}
