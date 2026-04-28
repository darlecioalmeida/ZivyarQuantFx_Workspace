<#
build_windows.ps1
Compila o projeto Rust para Windows (target GNU) usando MSYS2/MinGW quando disponível.

Uso:
  PowerShell:
    powershell -ExecutionPolicy Bypass -File .\build_windows.ps1
  Ou abra PowerShell, navegue até a pasta do projeto e execute:
    .\build_windows.ps1

Parâmetros opcionais (passar como argumentos nomeados):
  -ProjectDir "Y:\projetos\ZivyarQuantFx_Workspace\rust_core"
  -CargoTargetDir "C:\Users\darlecioalmeida\cargo-targets\zivyar"
#>

param(
  [string]$ProjectDir = "Y:\projetos\ZivyarQuantFx_Workspace\rust_core",
  [string]$CargoTargetDir = "$env:USERPROFILE\cargo-targets\zivyar"
)

Write-Host "Projeto: $ProjectDir"
Write-Host "Cargo target dir: $CargoTargetDir"

Write-Host "PATH (preview):" ( $env:PATH.Split(';') | Select-Object -First 5 )

if (-not (Test-Path -Path $CargoTargetDir)) {
  New-Item -ItemType Directory -Path $CargoTargetDir -Force | Out-Null
  if (-not (Test-Path -Path $CargoTargetDir)) {
    Write-Error "Falha ao criar $CargoTargetDir"
    exit 1
  }
}

# Detecta MSYS2 MinGW (padrao de instalacao)
$msysMinGW = 'C:\msys64\mingw64\bin'
if (Test-Path $msysMinGW) {
  Write-Host "MSYS2 MinGW detected at $msysMinGW - adding to PATH"
  $env:PATH = "$msysMinGW;" + $env:PATH
} else {
  Write-Warning "MSYS2 MinGW not found at $msysMinGW. Open 'MSYS2 MinGW 64-bit' or install MSYS2 to use GNU toolchain."
}

# Debug: localizar gcc/mingw toolchain
$mingwGcc = Get-Command x86_64-w64-mingw32-gcc -ErrorAction SilentlyContinue
if (-not $mingwGcc) { $mingwGcc = Get-Command x86_64-w64-mingw32-g++ -ErrorAction SilentlyContinue }
if (-not $mingwGcc) { $mingwGcc = Get-Command gcc -ErrorAction SilentlyContinue }
if ($mingwGcc) { Write-Host "Found compiler: $($mingwGcc.Source)" } else { Write-Warning "No MinGW gcc found in PATH" }

# Debug: rust/cargo versions
try { & rustc --version --verbose } catch { Write-Warning "rustc not found" }
try { & cargo --version } catch { Write-Warning "cargo not found" }

Write-Host "Ensuring Rust target x86_64-pc-windows-gnu (idempotent)..."
try {
  & rustup target add x86_64-pc-windows-gnu 2>$null
} catch {
  Write-Warning "rustup not found in PATH - check Rust installation on Windows."
}

if (-not (Test-Path $ProjectDir)) {
  Write-Error "Diretório de projeto não encontrado: $ProjectDir"
  exit 1
}

Push-Location $ProjectDir
try {
  Write-Host "Setting CARGO_TARGET_DIR=$CargoTargetDir"
  $env:CARGO_TARGET_DIR = $CargoTargetDir

  Write-Host "Starting build (release) for target x86_64-pc-windows-gnu using toolchain +stable-x86_64-pc-windows-gnu..."
  & cargo +stable-x86_64-pc-windows-gnu build --release --target x86_64-pc-windows-gnu
  $buildExitCode = $LASTEXITCODE
  if ($buildExitCode -ne 0) {
    Write-Error "Build failed (exit code $buildExitCode)."
    exit $buildExitCode
  }

  Write-Host "Build completed successfully."
  $exe = Join-Path -Path $CargoTargetDir -ChildPath 'release\\zivyar_quant_fx.exe'
  if (Test-Path $exe) {
    Write-Host "Executable generated: $exe"
  } else {
    Write-Warning "Executable not found at $exe - check cargo output."
  }
} finally {
  Pop-Location
}

exit 0
