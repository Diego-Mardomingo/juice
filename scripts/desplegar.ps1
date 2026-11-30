# Despliegue local de juice: compila en release, cierra el juice en marcha, copia el .exe a
# %LOCALAPPDATA%\Programs\juice\ y lo relanza.
#
# Uso (desde la raíz del repo):  pwsh scripts/desplegar.ps1

$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) { $cargo = 'cargo' }

Write-Host 'Compilando en release...'
& $cargo build --release --manifest-path (Join-Path $raiz 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'La compilación ha fallado' }
$nuevo = Join-Path $raiz 'target\release\juice.exe'

# Cierre limpio del juice en marcha (quita el Widget de la barra); si no responde, se fuerza.
if (Get-Process juice -ErrorAction SilentlyContinue) {
    Write-Host 'Cerrando el juice en marcha...'
    & $nuevo --salir
    $limite = (Get-Date).AddSeconds(5)
    while ((Get-Process juice -ErrorAction SilentlyContinue) -and (Get-Date) -lt $limite) {
        Start-Sleep -Milliseconds 100
    }
    Get-Process juice -ErrorAction SilentlyContinue | Stop-Process -Force
}

$destino = Join-Path $env:LOCALAPPDATA 'Programs\juice'
New-Item -ItemType Directory -Force $destino | Out-Null
Copy-Item $nuevo (Join-Path $destino 'juice.exe') -Force
Write-Host "Copiado a $destino"

Start-Process (Join-Path $destino 'juice.exe')
Write-Host 'juice relanzado.'
