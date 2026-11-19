param([string]$Workspace)
$ErrorActionPreference='Stop'
if(!$Workspace) {$Workspace=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..\..'))}
$testBase=Join-Path $Workspace ('work\installer-tests-'+[guid]::NewGuid().ToString())
$testRoot=Join-Path $testBase 'DriveScope'
$version=(Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '..\package.json')|ConvertFrom-Json).version
$setup=Join-Path $PSScriptRoot "..\release\DriveScope-$version-Setup.exe"
$registry='HKCU:\Software\7292fbac-2643-50a2-9a33-841e1ed48ed3'
$uninstallRegistry='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\7292fbac-2643-50a2-9a33-841e1ed48ed3'
$sentinel=Join-Path $testRoot 'unrelated-sentinel.txt'
function Check($Condition,[string]$Message) {if(!$Condition) {throw $Message};Write-Output "PASS: $Message"}
function CheckTestPath([string]$Value) {
  $absolute=[IO.Path]::GetFullPath($Value)
  $boundary=[IO.Path]::GetFullPath((Join-Path $Workspace 'work')).TrimEnd('\')+'\'
  if(!$absolute.StartsWith($boundary,[StringComparison]::OrdinalIgnoreCase)) {throw 'Test path is outside the workspace.'}
  return $absolute
}
$testRoot=CheckTestPath $testRoot
function Install([bool]$Desktop=$false) {
  $arguments=@('/S');if(!$Desktop) {$arguments+='/NODESKTOP'};$arguments+=('/D='+$testRoot)
  $process=Start-Process -FilePath $setup -ArgumentList $arguments -WindowStyle Hidden -Wait -PassThru
  return $process.ExitCode
}
if(Test-Path -LiteralPath $registry) {throw 'An existing installation is registered. Remove only the earlier disposable test installation before running this test.'}
New-Item -ItemType Directory -Path $testRoot -Force | Out-Null
Set-Content -LiteralPath $sentinel -Value 'Preserve this unrelated file.' -NoNewline
Check ((Install) -eq 2) 'Nonempty unrelated destination is rejected'
Check ((Get-Content -Raw -LiteralPath $sentinel) -eq 'Preserve this unrelated file.') 'Rejected install preserves files'
Remove-Item -LiteralPath $sentinel
[IO.Directory]::Delete($testRoot,$false)
Check ((Install) -eq 0) 'Clean per-user installation succeeds'
$desktopLink=Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'DriveScope.lnk'
$startLink=Join-Path ([Environment]::GetFolderPath('Programs')) 'DriveScope.lnk'
Check (!(Test-Path -LiteralPath $desktopLink)) 'Desktop shortcut can be omitted'
Check (Test-Path -LiteralPath $startLink) 'Start menu shortcut is created'
Check ((Get-ItemProperty -LiteralPath $uninstallRegistry).DisplayVersion -eq $version) 'Windows uninstall registration has the correct version'
$installedExe=Join-Path $testRoot 'DriveScope.exe'
$installedChecks=Start-Process -FilePath $installedExe -ArgumentList '--verify-ui' -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput (Join-Path $testBase 'installed-ui.log') -RedirectStandardError (Join-Path $testBase 'installed-ui-errors.log')
Check ($installedChecks.ExitCode -eq 0) 'Installed application passes integrated scan and file-safety checks'
$firstInstance=Start-Process -FilePath $installedExe -WindowStyle Hidden -PassThru
try {
  Start-Sleep -Seconds 2
  $secondInstance=Start-Process -FilePath $installedExe -WindowStyle Hidden -PassThru
  Check ($secondInstance.WaitForExit(10000)) 'Second launch exits instead of creating another application instance'
  Check (!$firstInstance.HasExited) 'First application instance remains running'
} finally {if(!$firstInstance.HasExited) {Stop-Process -Id $firstInstance.Id -Force}}
Set-Content -LiteralPath $sentinel -Value 'Preserve this unrelated file.' -NoNewline
New-Item -ItemType Directory -Path (Join-Path $testRoot 'personal-folder') | Out-Null
$nestedSentinel=Join-Path $testRoot 'personal-folder\notes.txt'
Set-Content -LiteralPath $nestedSentinel -Value 'Keep nested notes.' -NoNewline
$appData=Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'drivescope'
New-Item -ItemType Directory -Path $appData -Force | Out-Null
$settingsSentinel=Join-Path $appData ('installer-sentinel-'+[guid]::NewGuid().ToString()+'.txt')
Set-Content -LiteralPath $settingsSentinel -Value 'Saved settings survive.' -NoNewline
try {
  Check ((Install $true) -eq 0) 'Reinstall succeeds with unrelated files present'
  Check (Test-Path -LiteralPath $desktopLink) 'Desktop shortcut can be enabled'
  # Exercise the previous-installation upgrade path, rather than only equal-version reinstall.
  Set-ItemProperty -LiteralPath $uninstallRegistry -Name DisplayVersion -Value '1.3.0'
  Check ((Install $false) -eq 0) 'Registered older-version upgrade path succeeds'
  Check (!(Test-Path -LiteralPath $desktopLink)) 'Shortcut choice is respected during upgrade'
  Check ((Get-Content -Raw -LiteralPath $sentinel) -eq 'Preserve this unrelated file.') 'Upgrade preserves unrelated files'
  $collision=Join-Path $testRoot 'locales\en-US.pak'
  $original=[IO.File]::ReadAllBytes($collision)
  try {Add-Content -LiteralPath $collision -Value 'modified by the test';Check ((Install) -eq 2) 'Changed application files are preserved and block overwrite'}
  finally {[IO.File]::WriteAllBytes($collision,$original)}
  $uninstallCollision=Join-Path $testRoot 'Uninstall DriveScope.exe'
  $originalUninstaller=[IO.File]::ReadAllBytes($uninstallCollision)
  try {Add-Content -LiteralPath $uninstallCollision -Value 'modified by the test';Check ((Install) -eq 2) 'Changed uninstaller identity blocks overwrite'}
  finally {[IO.File]::WriteAllBytes($uninstallCollision,$originalUninstaller)}
  $linked=Join-Path $testRoot 'locales'
  $outside=CheckTestPath (Join-Path $testBase 'outside-locales')
  $linked=CheckTestPath $linked
  if(Test-Path -LiteralPath $outside) {throw 'Unexpected outside-locales test directory exists.'}
  Move-Item -LiteralPath $linked -Destination $outside
  New-Item -ItemType Junction -Path $linked -Target $outside | Out-Null
  $outsideSentinel=Join-Path $outside 'outside-sentinel.txt'
  Set-Content -LiteralPath $outsideSentinel -Value 'Do not follow this junction.' -NoNewline
  Check ((Install) -eq 2) 'Linked application directories block upgrade'
  $uninstaller=Start-Process -FilePath (Join-Path $testRoot 'Uninstall DriveScope.exe') -ArgumentList '/S' -WindowStyle Hidden -Wait -PassThru
  Check ($uninstaller.ExitCode -eq 0) 'Uninstall succeeds without recursive deletion'
  Check (Test-Path -LiteralPath $sentinel) 'Uninstall preserves an unrelated root file'
  Check (Test-Path -LiteralPath $nestedSentinel) 'Uninstall preserves unrelated nested files'
  Check ((Get-Content -Raw -LiteralPath $outsideSentinel) -eq 'Do not follow this junction.') 'Uninstall does not follow directory junctions'
  Check (Test-Path -LiteralPath (Join-Path $outside 'en-US.pak')) 'Files beyond the junction remain intact'
  Check (Test-Path -LiteralPath $settingsSentinel) 'Application data survives uninstall'
  Check (!(Test-Path -LiteralPath $uninstallRegistry)) 'Uninstall removes its Windows registration'
  Check (!(Test-Path -LiteralPath $startLink)) 'Uninstall removes its Start menu shortcut'
  Check (!(Test-Path -LiteralPath (Join-Path $testRoot 'DriveScope.exe'))) 'Uninstall removes owned application binaries'
  Write-Output 'Installer lifecycle verification passed. Disposable sentinel files are retained for inspection.'
} finally {if(Test-Path -LiteralPath $settingsSentinel) {Remove-Item -LiteralPath $settingsSentinel}}
