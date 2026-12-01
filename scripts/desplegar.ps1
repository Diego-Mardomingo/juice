# Despliegue local de juice: compila en release, monta el instalador y lo ejecuta, igual
# que haría un usuario. El instalador cierra el juice en marcha, lo instala (o actualiza)
# en %LOCALAPPDATA%\Programs\juice\ y lo relanza.
#
# Uso (desde la raíz del repo):  pwsh scripts/desplegar.ps1
# El instalador queda en target\release\instalador\juice-setup.exe.

$ErrorActionPreference = 'Stop'
$raiz = Split-Path -Parent $PSScriptRoot
$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) { $cargo = 'cargo' }
$manifiesto = Join-Path $raiz 'Cargo.toml'

Write-Host 'Compilando en release...'
& $cargo build --release --manifest-path $manifiesto
if ($LASTEXITCODE -ne 0) { throw 'La compilación ha fallado' }
& $cargo run --release --manifest-path $manifiesto --example empaquetar
if ($LASTEXITCODE -ne 0) { throw 'No se ha podido montar el instalador' }

$instalador = Join-Path $raiz 'target\release\instalador\juice-setup.exe'
Write-Host 'Instalando...'
# Solo se espera al instalador: -Wait esperaría también a juice, que sigue en marcha.
$proceso = Start-Process $instalador -PassThru
$proceso.WaitForExit()
if ($proceso.ExitCode -ne 0) { throw "El instalador ha fallado ($($proceso.ExitCode))" }
$exe = Join-Path $env:LOCALAPPDATA 'Programs\juice\juice.exe'
Write-Host "Instalado en $exe"
