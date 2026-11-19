param([Parameter(Mandatory = $true)][string]$Vhd, [Parameter(Mandatory = $true)][ValidateSet('fat', 'fat32', 'exfat', 'ntfs', 'refs')][string]$FileSystem, [int]$SizeMB = 128, [string]$Label = 'DSTEST')
# Creates a small virtual disk, formats it and prints its drive letter. Used by test/volumes.test.js to get real
# exFAT and FAT32 volumes. Attaching a virtual disk needs an elevated shell (CI runners have one); the throw-away
# disk is detached and deleted by the test.
$ErrorActionPreference = 'Stop'
$principal = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Creating a virtual disk needs an elevated shell.' }
$commands = Join-Path ([IO.Path]::GetTempPath()) ('ds-diskpart-' + [guid]::NewGuid().ToString('N') + '.txt')
@(
  "create vdisk file=`"$Vhd`" maximum=$SizeMB type=expandable",
  "select vdisk file=`"$Vhd`"",
  'attach vdisk',
  'create partition primary',
  "format fs=$FileSystem quick label=$Label",
  'assign'
) | Set-Content -LiteralPath $commands -Encoding ascii
try {
  $output = & diskpart.exe /s $commands
  if ($LASTEXITCODE -ne 0) { throw ('diskpart failed: ' + ($output -join ' ')) }
} finally {
  Remove-Item -LiteralPath $commands -Force -ErrorAction SilentlyContinue
}
$letter = (Get-DiskImage -ImagePath $Vhd | Get-Disk | Get-Partition | Get-Volume).DriveLetter
if (-not $letter) { throw 'The virtual disk was formatted but has no drive letter.' }
Write-Output $letter
