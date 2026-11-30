# Genera docs/img/hero.png (cabecera del README e imagen social del repo, 1280×640) con la
# jarra y el Widget que dibuja `cargo run --example capturas_readme`; ejecutar ese antes.
#
# Uso (desde la raíz del repo):  pwsh scripts/generar_hero.ps1
$Img = Join-Path (Split-Path -Parent $PSScriptRoot) 'docs/img'
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$W = 1280; $H = 640
$bmp = New-Object System.Drawing.Bitmap $W, $H
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = 'AntiAlias'; $g.TextRenderingHint = 'AntiAliasGridFit'; $g.InterpolationMode = 'HighQualityBicubic'

# Fondo: casi negro con un halo naranja detrás de la jarra.
$g.Clear([System.Drawing.Color]::FromArgb(255, 0x12, 0x14, 0x18))
$halo = New-Object System.Drawing.Drawing2D.GraphicsPath
$halo.AddEllipse(-160, -260, 900, 820)
$pb = New-Object System.Drawing.Drawing2D.PathGradientBrush $halo
$pb.CenterColor = [System.Drawing.Color]::FromArgb(70, 0xEF, 0x9F, 0x27)
$pb.SurroundColors = @([System.Drawing.Color]::FromArgb(0, 0xEF, 0x9F, 0x27))
$g.FillPath($pb, $halo)

# Jarra y título.
$jarra = [System.Drawing.Image]::FromFile((Join-Path $Img 'jarra-256.png'))
$g.DrawImage($jarra, 96, 100, 200, 200)
$blanco = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 0xF5, 0xF5, 0xF5))
$gris = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 0xB4, 0xB4, 0xB4))
$naranja = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 0xEF, 0x9F, 0x27))
$titulo = New-Object System.Drawing.Font 'Segoe UI Variable Display', 118, ([System.Drawing.FontStyle]::Bold), ([System.Drawing.GraphicsUnit]::Pixel)
$lema = New-Object System.Drawing.Font 'Segoe UI Variable Display', 34, ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
$nota = New-Object System.Drawing.Font 'Segoe UI Variable Text', 22, ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
$g.DrawString('juice', $titulo, $blanco, 318, 96)
$g.DrawString('La batería de tus cascos y tu ratón,', $lema, $blanco, 330, 268)
$g.DrawString('dentro de la barra de tareas de Windows 11.', $lema, $gris, 330, 312)
$g.DrawString('Bluetooth  ·  ratón VXE  ·  JBL Quantum 360  ·  salida de audio', $nota, $naranja, 332, 384)

# Barra de tareas al pie, con el Widget real a la izquierda de la bandeja.
$alto = 96; $y = $H - $alto
$fondoBarra = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 0x1C, 0x20, 0x26))
$g.FillRectangle($fondoBarra, 0, $y, $W, $alto)
$linea = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(40, 255, 255, 255)), 1
$g.DrawLine($linea, 0, $y, $W, $y)
$widget = [System.Drawing.Image]::FromFile((Join-Path $Img 'barra-oscuro.png'))
$reloj = New-Object System.Drawing.Font 'Segoe UI Variable Text', 24, ([System.Drawing.FontStyle]::Regular), ([System.Drawing.GraphicsUnit]::Pixel)
$formato = New-Object System.Drawing.StringFormat; $formato.Alignment = 'Far'
$g.DrawString("18:42`n01/12/2026", $reloj, $blanco, (New-Object System.Drawing.RectangleF 0, ($y + 16), ($W - 32), 70), $formato)
$g.DrawImage($widget, ($W - 200 - $widget.Width), $y, $widget.Width, $widget.Height)

$bmp.Save((Join-Path $Img 'hero.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$jarra.Dispose(); $widget.Dispose(); $g.Dispose(); $bmp.Dispose()
'hero.png listo'
