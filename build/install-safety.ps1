param([ValidateSet('Validate','Register','Remove')][string]$Mode,[Parameter(Mandatory=$true)][string]$InstallRoot,[Parameter(Mandatory=$true)][string]$Manifest,[string]$RegistryKey,[string]$SourceUninstaller)
$ErrorActionPreference='Stop'
function FullPath([string]$Value) {return [IO.Path]::GetFullPath($Value).TrimEnd('\')}
function NoLinks([string]$Target) {
  $cursor=FullPath $Target
  while($cursor) {
    $node=Get-Item -Force -LiteralPath $cursor -ErrorAction SilentlyContinue
    if($node -and ($node.Attributes -band [IO.FileAttributes]::ReparsePoint)) {throw "Linked location is not allowed: $cursor"}
    $parent=[IO.Directory]::GetParent($cursor);if(!$parent) {break};$cursor=$parent.FullName
  }
}
function ReadManifest([string]$File) {
  NoLinks $File
  $value=Get-Content -Raw -LiteralPath $File | ConvertFrom-Json
  if($value.appId -ne 'local.drivescope.desktop' -or !$value.version -or !$value.files) {throw 'Unrecognized application manifest.'}
  foreach($entry in $value.files) {
    if([string]::IsNullOrWhiteSpace($entry.path) -or [IO.Path]::IsPathRooted($entry.path) -or $entry.path -match '(^|[\\/])\.\.?([\\/]|$)|:|[\x00-\x1f]' -or $entry.sha256 -notmatch '^[a-f0-9]{64}$') {throw 'Invalid manifest entry.'}
  }
  return $value
}
function EntryPath([string]$Relative) {
  $p=FullPath ([IO.Path]::Combine($script:targetRoot,$Relative.Replace('/','\')))
  if(!$p.StartsWith($script:targetRoot+'\',[StringComparison]::OrdinalIgnoreCase)) {throw 'Manifest path escapes application directory.'}
  return $p
}
function Hash([string]$File) {
  $stream=[IO.File]::OpenRead($File);$algorithm=[Security.Cryptography.SHA256]::Create()
  try {return [BitConverter]::ToString($algorithm.ComputeHash($stream)).Replace('-','').ToLowerInvariant()}
  finally {$stream.Dispose();$algorithm.Dispose()}
}
try {
  $script:targetRoot=FullPath $InstallRoot
  if([IO.Path]::GetFileName($targetRoot) -ine 'DriveScope') {throw 'Choose a dedicated folder named DriveScope (for example, Apps\DriveScope).'}
  NoLinks $targetRoot
  $expected=ReadManifest $Manifest
  $ownedFile=Join-Path $targetRoot 'drivescope-owned.json'
  if($Mode -eq 'Validate') {
    $registeredRoot=$null
    if($RegistryKey) {$registration=Get-ItemProperty -LiteralPath ('HKCU:\'+$RegistryKey) -ErrorAction SilentlyContinue;if($registration.InstallLocation) {$registeredRoot=FullPath $registration.InstallLocation}}
    $existing=@();if(Test-Path -LiteralPath $targetRoot) {$existing=@(Get-ChildItem -Force -LiteralPath $targetRoot)}
    $prior=$null
    if($existing.Count) {
      if(!(Test-Path -LiteralPath $ownedFile) -or !$RegistryKey) {throw 'This folder contains unrelated files. Choose a new, empty DriveScope folder.'}
      if($registeredRoot -ine $targetRoot) {throw 'This is not the registered DriveScope installation.'}
      $prior=ReadManifest $ownedFile
      foreach($entry in $prior.files) {$p=EntryPath $entry.path;NoLinks $p;if(Test-Path -LiteralPath $p) {if((Hash $p) -ne $entry.sha256) {throw "An application file was changed. It will be preserved: $p"}}}
    }
    $priorPaths=@{};if($prior) {foreach($entry in $prior.files) {$priorPaths[$entry.path.ToLowerInvariant()]=$true}}
    foreach($entry in $expected.files) {$p=EntryPath $entry.path;NoLinks $p;if((Test-Path -LiteralPath $p) -and !$priorPaths.ContainsKey($entry.path.ToLowerInvariant())) {throw "An unrelated file would be overwritten: $p"}}
    foreach($link in @((Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'DriveScope.lnk'),(Join-Path ([Environment]::GetFolderPath('Programs')) 'DriveScope.lnk'))) {
      if(Test-Path -LiteralPath $link) {NoLinks $link;$shortcut=(New-Object -ComObject WScript.Shell).CreateShortcut($link);$linkTarget=FullPath $shortcut.TargetPath;$knownOld=$registeredRoot -and ($linkTarget -ieq (Join-Path $registeredRoot 'DriveScope.exe'));if($linkTarget -ine (Join-Path $targetRoot 'DriveScope.exe') -and !$knownOld) {throw "An unrelated shortcut already uses this name: $link"}}
    }
    Write-Output 'Application directory verified.'
  } elseif($Mode -eq 'Register') {
    $uninstaller=EntryPath 'Uninstall DriveScope.exe';NoLinks $uninstaller
    $expected.files=@($expected.files)+@([pscustomobject]@{path='Uninstall DriveScope.exe';sha256=(Hash $uninstaller)})
    [IO.File]::WriteAllText($ownedFile,($expected | ConvertTo-Json -Depth 6),(New-Object Text.UTF8Encoding($false)))
    Write-Output 'Installed-file manifest finalized.'
  } else {
    $markerMatches=$false;$uninstallerEntry=$null
    if(Test-Path -LiteralPath $ownedFile) {
      $installed=ReadManifest $ownedFile
      $map=@{};foreach($entry in $installed.files) {$map[$entry.path]=$entry.sha256}
      $markerMatches=($installed.version -eq $expected.version -and $installed.files.Count -eq ($expected.files.Count+1))
      foreach($entry in $expected.files) {if($map[$entry.path] -ne $entry.sha256) {$markerMatches=$false}}
      $uninstallerEntry=$installed.files | Where-Object {$_.path -eq 'Uninstall DriveScope.exe'}
      if(!$uninstallerEntry) {$markerMatches=$false}
    }
    # Only embedded, build-generated ownership entries are eligible. No recursive deletion.
    foreach($entry in $expected.files) {
      $p=EntryPath $entry.path
      try {NoLinks $p} catch {Write-Output "Preserved linked path: $p";continue}
      if(Test-Path -LiteralPath $p) {if((Hash $p) -eq $entry.sha256) {Remove-Item -LiteralPath $p -Force} else {Write-Output "Preserved changed file: $p"}}
    }
    if($markerMatches) {
      $uninstaller=EntryPath 'Uninstall DriveScope.exe';NoLinks $uninstaller
      if((Test-Path -LiteralPath $uninstaller) -and $SourceUninstaller -and (Hash $uninstaller) -eq $uninstallerEntry.sha256 -and (Hash $SourceUninstaller) -eq $uninstallerEntry.sha256) {Remove-Item -LiteralPath $uninstaller -Force}
      Remove-Item -LiteralPath $ownedFile -Force
    }
    $dirs=@{};foreach($entry in $expected.files) {$d=[IO.Path]::GetDirectoryName((EntryPath $entry.path));while($d -and $d -ine $targetRoot) {$dirs[$d]=$true;$d=[IO.Path]::GetDirectoryName($d)}}
    foreach($d in @($dirs.Keys | Sort-Object Length -Descending)) {try {NoLinks $d;if((Test-Path -LiteralPath $d) -and @(Get-ChildItem -Force -LiteralPath $d).Count -eq 0) {[IO.Directory]::Delete($d,$false)}} catch {Write-Output "Preserved directory: $d"}}
    Write-Output 'Owned application files removed; unrelated files preserved.'
  }
  exit 0
} catch {Write-Output $_.Exception.Message;exit 1}
