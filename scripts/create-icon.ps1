$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent $PSScriptRoot
$dir = Join-Path $root 'src-tauri\icons'
New-Item -ItemType Directory -Path $dir -Force | Out-Null
foreach ($size in @(32,128,256)) {
    $bitmap = New-Object System.Drawing.Bitmap $size,$size
    $g = [System.Drawing.Graphics]::FromImage($bitmap)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.Clear([System.Drawing.Color]::Transparent)
    $scale = $size / 256.0
    $g.ScaleTransform($scale,$scale)
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddArc(12,12,48,48,180,90); $path.AddArc(196,12,48,48,270,90)
    $path.AddArc(196,196,48,48,0,90); $path.AddArc(12,196,48,48,90,90); $path.CloseFigure()
    $brush = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(38,104,235))
    $g.FillPath($brush,$path)
    $white = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::White)
    $g.FillRectangle($white,58,139,34,57); $g.FillRectangle($white,111,104,34,92); $g.FillRectangle($white,164,65,34,131)
    $name = if ($size -eq 256) { '128x128@2x.png' } else { "$($size)x$($size).png" }
    $bitmap.Save((Join-Path $dir $name),[System.Drawing.Imaging.ImageFormat]::Png)
    $white.Dispose(); $brush.Dispose(); $path.Dispose(); $g.Dispose(); $bitmap.Dispose()
}
$png = [System.IO.File]::ReadAllBytes((Join-Path $dir '128x128@2x.png'))
$stream = [System.IO.File]::Create((Join-Path $dir 'icon.ico'))
$writer = New-Object System.IO.BinaryWriter $stream
$writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]1)
$writer.Write([byte]0); $writer.Write([byte]0); $writer.Write([byte]0); $writer.Write([byte]0)
$writer.Write([uint16]1); $writer.Write([uint16]32); $writer.Write([uint32]$png.Length); $writer.Write([uint32]22)
$writer.Write($png); $writer.Dispose()

