param([Parameter(Mandatory=$true)][string]$Workspace)
$ErrorActionPreference='Stop'
$testRoot=Get-Content -Raw -LiteralPath (Join-Path $Workspace 'work\same-version-install-root.txt')
$testRoot=[IO.Path]::GetFullPath($testRoot)
$boundary=[IO.Path]::GetFullPath((Join-Path $Workspace 'work')).TrimEnd('\')+'\'
if(!$testRoot.StartsWith($boundary,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($testRoot) -ne 'DriveScope') {throw 'Invalid disposable test directory.'}
$version=(Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '..\package.json')|ConvertFrom-Json).version
$setup=Join-Path $PSScriptRoot "..\release\DriveScope-$version-Setup.exe"
$exe=Join-Path $testRoot 'DriveScope.exe'
function Check($Condition,[string]$Message) {if(!$Condition) {throw $Message};Write-Output ('PASS: '+$Message)}
$registered=(Get-ItemProperty 'HKCU:\Software\7292fbac-2643-50a2-9a33-841e1ed48ed3').InstallLocation
Check ($registered -eq $testRoot) 'Only the disposable previous installation is registered'
function Install {
  $p=Start-Process -FilePath $setup -ArgumentList @('/S','/NODESKTOP',('/D='+$testRoot)) -WindowStyle Hidden -Wait -PassThru
  return $p.ExitCode
}
$probe=Start-Process -FilePath $exe -WindowStyle Hidden -PassThru
try {Start-Sleep -Seconds 2;Check ((Install) -eq 2) 'Setup refuses to replace a running application';Check (!$probe.HasExited) 'Setup does not close the running application'}
finally {if(!$probe.HasExited) {Stop-Process -Id $probe.Id -Force}}
Start-Sleep -Seconds 2
Check ((Install) -eq 0) 'Corrected installer updates the previous build with the same version'
$expected=Join-Path $PSScriptRoot '..\release\fix-staging\win-unpacked\resources\app.asar'
$actual=Join-Path $testRoot 'resources\app.asar'
Check ((Get-FileHash -LiteralPath $actual).Hash -eq (Get-FileHash -LiteralPath $expected).Hash) 'Installed application bytes match the corrected build'
Check ((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\7292fbac-2643-50a2-9a33-841e1ed48ed3').DisplayVersion -eq $version) "Displayed version remains $version"
$sentinel=Join-Path $testRoot 'unrelated-update-sentinel.txt'
Check ((Get-Content -Raw -LiteralPath $sentinel) -eq 'Preserve this file across the same-version update.') 'Same-version update preserves unrelated files'
$checks=Start-Process -FilePath $exe -ArgumentList '--verify-ui' -WindowStyle Hidden -Wait -PassThru -RedirectStandardOutput (Join-Path $Workspace 'work\same-version-ui.log') -RedirectStandardError (Join-Path $Workspace 'work\same-version-ui-errors.log')
Check ($checks.ExitCode -eq 0) 'Updated installed app passes threshold, driver separation, sorting and safety checks'
$remove=Start-Process -FilePath (Join-Path $testRoot 'Uninstall DriveScope.exe') -ArgumentList '/S' -WindowStyle Hidden -Wait -PassThru
Check ($remove.ExitCode -eq 0) 'Corrected installer uninstalls cleanly'
Check (Test-Path -LiteralPath $sentinel) 'Uninstall preserves the unrelated update sentinel'
Check (!(Test-Path 'HKCU:\Software\7292fbac-2643-50a2-9a33-841e1ed48ed3')) 'Disposable installation registration is removed'
Write-Output 'Same-version update verification passed.'
