[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding
$ErrorActionPreference = 'SilentlyContinue'
$items = @()
$keys = @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*')
foreach ($entry in (Get-ItemProperty -Path $keys)) {
  if (!$entry.DisplayName -or $entry.SystemComponent -eq 1 -or $entry.ParentKeyName) { continue }
  $location = [Environment]::ExpandEnvironmentVariables([string]$entry.InstallLocation).Trim('"')
  $inferred = $false
  if (!$location -and $entry.DisplayIcon) {
    $iconPath = [Environment]::ExpandEnvironmentVariables([string]$entry.DisplayIcon)
    if ($iconPath -match '^"([A-Za-z]:\\[^"\r\n]+\.exe)"' -or $iconPath -match '^([A-Za-z]:\\[^"\r\n]+?\.exe)(?:,|$)') {
      $exe = $matches[1]
      if (Test-Path -LiteralPath $exe -PathType Leaf) { $location = Split-Path -LiteralPath $exe; $inferred = $true }
    }
  }
  $items += [PSCustomObject]@{Name=[string]$entry.DisplayName; Location=$location; Publisher=[string]$entry.Publisher; Version=[string]$entry.DisplayVersion; Size=([double]$entry.EstimatedSize * 1024); Kind='Desktop app'; Inferred=$inferred}
}
foreach ($entry in (Get-AppxPackage | Where-Object { !$_.IsFramework -and !$_.IsResourcePackage -and $_.InstallLocation -and $_.SignatureKind -ne 'System' })) {
  $items += [PSCustomObject]@{Name=[string]$entry.Name; Location=[string]$entry.InstallLocation; Publisher=[string]$entry.Publisher; Version=[string]$entry.Version; Size=0; Kind='Store app'; Inferred=$false}
}
ConvertTo-Json -InputObject @($items) -Compress -Depth 3
