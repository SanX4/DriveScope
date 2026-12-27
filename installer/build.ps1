# Builds DriveScope into release\: the setup program, the portable program, the licences and SHA256SUMS.txt.
#   powershell -ExecutionPolicy Bypass -File installer\build.ps1
# It needs Rust (MSVC) and NSIS 3 (https://nsis.sourceforge.io; -MakeNsis names another copy). Nothing is uploaded.
# -Exe and -Id make a setup program for tests only: of that program, under that name in Windows.
param([string]$MakeNsis,[string]$Out,[string]$Exe,[string]$Id='DriveScope')
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot
if(!$Out) {$Out=Join-Path $root 'release'}
$version=[regex]::Match((Get-Content -Raw (Join-Path $root 'crates\drivescope-app\Cargo.toml')),'(?m)^version = "(.+)"').Groups[1].Value
if(!$MakeNsis) {
  $known=@((Get-Command makensis -ErrorAction SilentlyContinue).Source,"${env:ProgramFiles(x86)}\NSIS\makensis.exe")
  $MakeNsis=$known | Where-Object {$_ -and (Test-Path -LiteralPath $_)} | Select-Object -First 1
  if(!$MakeNsis) {throw 'NSIS was not found. Install it from https://nsis.sourceforge.io, or pass -MakeNsis <path to makensis.exe>.'}
}

Push-Location $root
try {
  $real=!$Exe
  if($real) {
    cargo build --release --locked -p drivescope-app
    if($LASTEXITCODE) {throw 'The build failed.'}
    $Exe=Join-Path $root 'target\release\DriveScope.exe'
  } elseif($Id -eq 'DriveScope') {throw 'Give a test its own -Id.'}
  $Exe=(Resolve-Path -LiteralPath $Exe).Path
  $text=[Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($Exe))
  # A clean Windows may lack the Visual C++ Redistributable, and the test hooks must never ship.
  if($text.Contains('VCRUNTIME140')) {throw 'The program needs VCRUNTIME140.dll. Build it with the static C runtime (see .cargo\config.toml).'}
  if($real -and $text.Contains('DRIVESCOPE_TEST_')) {throw 'The program contains the test hooks.'}

  $art=Join-Path $root 'target\setup-art'
  & (Join-Path $PSScriptRoot 'art.ps1') -Out $art
  New-Item -ItemType Directory -Path $Out -Force | Out-Null
  $Out=(Resolve-Path -LiteralPath $Out).Path
  $setup=Join-Path $Out "DriveScope-$version-Setup.exe"; $portable=Join-Path $Out "DriveScope-$version-Portable.exe"; $licences=Join-Path $Out 'THIRD-PARTY-LICENSES.txt'
  & $MakeNsis /V2 /WX "/DVERSION=$version" "/DID=$Id" "/DEXE=$Exe" "/DOUT=$setup" "/DART=$art" (Join-Path $PSScriptRoot 'DriveScope.nsi')
  if($LASTEXITCODE) {throw 'The setup program was not built.'}
  Copy-Item -LiteralPath $Exe -Destination $portable
  Copy-Item -LiteralPath (Join-Path $root 'THIRD-PARTY-LICENSES.txt') -Destination $licences
  $sums=foreach($file in $setup,$portable,$licences) {'{0} *{1}' -f (Get-FileHash -LiteralPath $file).Hash.ToLower(),(Split-Path $file -Leaf)}
  [IO.File]::WriteAllText((Join-Path $Out 'SHA256SUMS.txt'),(($sums -join "`n")+"`n"))
  foreach($file in $setup,$portable) {'{0}: {1:N2} MB' -f $file,((Get-Item -LiteralPath $file).Length/1e6)}
} finally {Pop-Location}
