# Genera docs/img/hero.png (cabecera del README e imagen social del repo, 1280×640).
#
# La idea es una lupa: abajo, la barra de tareas a tamaño real con el Widget enmarcado; arriba,
# el mismo Widget ampliado, unidos por el haz de la proyección. Las piezas (jarra y Widget a 1× y
# a 2,5×) las dibuja `cargo run --example capturas_readme`; ejecutar ese antes.
#
# Uso (desde la raíz del repo):  pwsh scripts/generar_hero.ps1
$Raiz = Split-Path -Parent $PSScriptRoot
$Img = Join-Path $Raiz 'docs/img'
$Piezas = Join-Path $Raiz 'target/hero'
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function Color([int]$a, [int]$hex) {
    [System.Drawing.Color]::FromArgb($a, ($hex -shr 16) -band 0xFF, ($hex -shr 8) -band 0xFF, $hex -band 0xFF)
}
function Redondeado([float]$x, [float]$y, [float]$w, [float]$h, [float]$r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    $p
}
function Fuente([string]$familia, [float]$px, [string]$estilo = 'Regular') {
    New-Object System.Drawing.Font $familia, $px, ([System.Drawing.FontStyle]::$estilo), ([System.Drawing.GraphicsUnit]::Pixel)
}

$W = 1280; $H = 640
$NARANJA = 0xEF9F27; $BARRA = 0x1C2026; $FONDO = 0x0F1114

$bmp = New-Object System.Drawing.Bitmap $W, $H
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.SmoothingMode = 'AntiAlias'; $g.TextRenderingHint = 'AntiAliasGridFit'
$g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'
$g.Clear((Color 255 $FONDO))

$jarra = [System.Drawing.Image]::FromFile((Join-Path $Img 'jarra-256.png'))
$zoom = [System.Drawing.Image]::FromFile((Join-Path $Piezas 'widget-zoom.png'))
$real = [System.Drawing.Image]::FromFile((Join-Path $Piezas 'widget-1x.png'))

# --- Barra de tareas a tamaño real (48 px), con el Widget a la izquierda del reloj. ---
$altoBarra = 48; $yBarra = $H - $altoBarra
$g.FillRectangle((New-Object System.Drawing.SolidBrush (Color 255 $BARRA)), 0, $yBarra, $W, $altoBarra)
$g.DrawLine((New-Object System.Drawing.Pen (Color 28 0xFFFFFF), 1), 0, $yBarra, $W, $yBarra)
$reloj = Fuente 'Segoe UI Variable Text' 12
$derecha = New-Object System.Drawing.StringFormat; $derecha.Alignment = 'Far'
$blanco = New-Object System.Drawing.SolidBrush (Color 255 0xF2F2F2)
$g.DrawString("18:42`n01/12/2026", $reloj, $blanco, (New-Object System.Drawing.RectangleF 0, ($yBarra + 7), ($W - 16), 40), $derecha)
$xReal = $W - 104 - $real.Width
$g.DrawImage($real, $xReal, $yBarra, $real.Width, $real.Height)

# --- El Widget ampliado, en su trozo de barra. ---
$padX = 40; $padY = 20
$wPanel = $zoom.Width + 2 * $padX; $hPanel = $zoom.Height + 2 * $padY
$xPanel = [math]::Round(($W - $wPanel) / 2); $yPanel = 206

# Marco de la lupa sobre el Widget real.
$m = 4
$xMarco = $xReal - $m; $yMarco = $yBarra + $m; $wMarco = $real.Width + 2 * $m; $hMarco = $altoBarra - 2 * $m

# Haz de la proyección: del marco pequeño al panel grande.
$izqArriba = New-Object System.Drawing.PointF ($xPanel + 16), ($yPanel + $hPanel)
$derArriba = New-Object System.Drawing.PointF ($xPanel + $wPanel - 16), ($yPanel + $hPanel)
$derAbajo = New-Object System.Drawing.PointF ($xMarco + $wMarco - 6), $yMarco
$izqAbajo = New-Object System.Drawing.PointF ($xMarco + 6), $yMarco
$haz = New-Object System.Drawing.Drawing2D.GraphicsPath
$haz.AddPolygon([System.Drawing.PointF[]]@($izqArriba, $derArriba, $derAbajo, $izqAbajo))
$degradado = New-Object System.Drawing.Drawing2D.LinearGradientBrush (
    (New-Object System.Drawing.PointF 0, ($yPanel + $hPanel)), (New-Object System.Drawing.PointF 0, $yMarco),
    (Color 10 $NARANJA), (Color 44 $NARANJA))
$g.FillPath($degradado, $haz)
$rayo = New-Object System.Drawing.Pen (Color 150 $NARANJA), 1.5
$g.DrawLine($rayo, $izqArriba, $izqAbajo)
$g.DrawLine($rayo, $derArriba, $derAbajo)

$panel = Redondeado $xPanel $yPanel $wPanel $hPanel 16
$g.FillPath((New-Object System.Drawing.SolidBrush (Color 255 $BARRA)), $panel)
$g.DrawImage($zoom, $xPanel + $padX, $yPanel + $padY, $zoom.Width, $zoom.Height)
$g.DrawPath((New-Object System.Drawing.Pen (Color 200 $NARANJA), 2), $panel)

$marco = Redondeado $xMarco $yMarco $wMarco $hMarco 6
$g.DrawPath((New-Object System.Drawing.Pen (Color 255 $NARANJA), 2), $marco)

# Escala de la ampliación, en la esquina del panel.
$etiqueta = Fuente 'Segoe UI Variable Text' 15 'Bold'
$g.DrawString('×2,5', $etiqueta, (New-Object System.Drawing.SolidBrush (Color 255 $NARANJA)),
    (New-Object System.Drawing.RectangleF $xPanel, ($yPanel - 26), $wPanel, 22), $derecha)

# --- Cabecera: jarra y nombre a la izquierda, lema a la derecha. ---
$g.DrawImage($jarra, $xPanel - 4, 58, 84, 84)
$g.DrawString('juice', (Fuente 'Segoe UI Variable Display' 88 'Bold'), $blanco, $xPanel + 78, 34)
$lema = Fuente 'Segoe UI Variable Display' 28
$gris = New-Object System.Drawing.SolidBrush (Color 255 0x9AA0A8)
$xLema = $xPanel + $wPanel
$g.DrawString('La batería de tus cascos y tu ratón,', $lema, $blanco, (New-Object System.Drawing.RectangleF 0, 66, $xLema, 40), $derecha)
$g.DrawString('dentro de la barra de tareas de Windows 11.', $lema, $gris, (New-Object System.Drawing.RectangleF 0, 102, $xLema, 40), $derecha)

$bmp.Save((Join-Path $Img 'hero.png'), [System.Drawing.Imaging.ImageFormat]::Png)
$jarra.Dispose(); $zoom.Dispose(); $real.Dispose(); $g.Dispose(); $bmp.Dispose()
'hero.png listo'
