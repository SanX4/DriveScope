# Draws the pictures of the setup program (the side of its first and last page, and the badge at the top of the others)
# from the logo kit, once for each Windows scaling: 100, 125, 150 and 200 percent.
param([Parameter(Mandatory=$true)][string]$Out)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$root=Split-Path $PSScriptRoot
New-Item -ItemType Directory -Path $Out -Force | Out-Null
$fonts=New-Object Drawing.Text.PrivateFontCollection
foreach($name in 'Inter-Regular','Inter-SemiBold') {$fonts.AddFontFile((Join-Path $root "crates\drivescope-app\ui\fonts\$name.ttf"))}
function Color([string]$Hex) {[Drawing.ColorTranslator]::FromHtml($Hex)}
function Find-Font([string]$Name,[single]$Pixels) {
  $family=$fonts.Families | Where-Object {$_.Name -eq $Name} | Select-Object -First 1
  if(!$family) {throw "The typeface $Name was not loaded."}
  $style=[Drawing.FontStyle]::Regular
  if(!$family.IsStyleAvailable($style)) {$style=[Drawing.FontStyle]::Bold}
  New-Object Drawing.Font($family,$Pixels,$style,[Drawing.GraphicsUnit]::Pixel)
}
function Draw([string]$Name,[int]$Width,[int]$Height,[scriptblock]$Paint) {
  $picture=New-Object Drawing.Bitmap($Width,$Height,[Drawing.Imaging.PixelFormat]::Format24bppRgb)
  $g=[Drawing.Graphics]::FromImage($picture)
  $g.SmoothingMode='AntiAlias'; $g.InterpolationMode='HighQualityBicubic'; $g.PixelOffsetMode='HighQuality'; $g.TextRenderingHint='AntiAliasGridFit'
  & $Paint $g
  $g.Dispose()
  $picture.Save((Join-Path $Out $Name),[Drawing.Imaging.ImageFormat]::Bmp)
  $picture.Dispose()
}
$symbol=[Drawing.Image]::FromFile((Join-Path $root 'brand\png\drivescope-symbol-on-dark-512.png'))
$badge=[Drawing.Image]::FromFile((Join-Path $root 'brand\png\drivescope-app-icon-256.png'))
foreach($dpi in 96,120,144,192) {
  # The sizes Windows gives these places when the text is Segoe UI 9.
  $scale=$dpi/96;$s=$scale*1.16
  Draw "side-$dpi.bmp" ([int](191*$scale)) ([int](362*$scale)) {
    param($g)
    $g.Clear([Drawing.Color]::Black)
    # The soft sheen of the icon tile, from its top-left corner.
    $path=New-Object Drawing.Drawing2D.GraphicsPath
    $path.AddEllipse([single](-190*$s),[single](-190*$s),[single](380*$s),[single](380*$s))
    $glow=New-Object Drawing.Drawing2D.PathGradientBrush($path)
    $glow.CenterColor=Color '#1D1F24'; $glow.SurroundColors=@([Drawing.Color]::Black)
    $g.FillPath($glow,$path)
    $g.DrawImage($symbol,[single](20*$s),[single](28*$s),[single](56*$s),[single](56*$s))
    $paper=New-Object Drawing.SolidBrush(Color '#F2F3F6'); $steel=New-Object Drawing.SolidBrush(Color '#A9C9FF')
    $flush=[Drawing.StringFormat]::GenericTypographic
    $g.DrawString('DriveScope',(Find-Font 'Inter SemiBold' (21*$s)),$paper,[single](20*$s),[single](242*$s),$flush)
    $g.DrawString('See what fills your drives',(Find-Font 'Inter' (10.5*$s)),$steel,[single](20*$s),[single](271*$s),$flush)
  }
  Draw "header-$dpi.bmp" ([int](175*$scale)) ([int](66*$scale)) {
    param($g)
    $g.Clear([Drawing.Color]::White)
    $g.DrawImage($badge,[single](104*$s),[single](11*$s),[single](35*$s),[single](35*$s))
  }
}
$symbol.Dispose(); $badge.Dispose()
