@echo off
rem build_windows.cmd
rem Compila o projeto Rust para Windows (target GNU) usando MSYS2/MinGW quando disponível

setlocal enabledelayedexpansion

:: Usuário pode sobrescrever PROJECT_DIR e CARGO_TARGET_DIR antes de executar
if "%PROJECT_DIR%"=="" set "PROJECT_DIR=Y:\projetos\ZivyarQuantFx_Workspace\rust_core"
if "%CARGO_TARGET_DIR%"=="" set "CARGO_TARGET_DIR=%USERPROFILE%\cargo-targets\zivyar"

echo Projeto: %PROJECT_DIR%
echo Cargo target dir: %CARGO_TARGET_DIR%

if not exist "%CARGO_TARGET_DIR%" (
  mkdir "%CARGO_TARGET_DIR%"
  if errorlevel 1 (
    echo Falha ao criar %CARGO_TARGET_DIR%
    exit /b 1
  )
)

:: Se MSYS2 estiver instalado no caminho padrão, adiciona o MinGW64 ao PATH
if exist "C:\msys64\mingw64\bin\x86_64-w64-mingw32-g++.exe" (
  echo MSYS2 MinGW detectado, ajustando PATH...
  set "PATH=C:\msys64\mingw64\bin;%PATH%"
) else (
  echo AVISO: MSYS2 MinGW não encontrado em C:\msys64\mingw64\bin
  echo Se estiver usando GNU toolchain, abra o terminal MSYS2 MinGW x64 antes de rodar este script
)

:: Adiciona target GNU (idempotente)
echo Garantindo target Rust x86_64-pc-windows-gnu...
rustup target add x86_64-pc-windows-gnu 2>nul

pushd "%PROJECT_DIR%" || (
  echo Diretório de projeto não encontrado: %PROJECT_DIR%
  exit /b 1
)

set "CARGO_TARGET_DIR=%CARGO_TARGET_DIR%"
echo Iniciando build (release) para target x86_64-pc-windows-gnu...
cargo build --release --target x86_64-pc-windows-gnu
set "STATUS=!ERRORLEVEL!"

if "%STATUS%"=="0" (
  echo Build concluído com sucesso.
  set "EXE=%CARGO_TARGET_DIR%\release\zivyar_quant_fx.exe"
  if exist "%EXE%" (
    echo Executável gerado: %EXE%
  ) else (
    echo Executável não encontrado em %CARGO_TARGET_DIR%\release — verifique a saída do cargo
  )
) else (
  echo Build falhou (exit code %STATUS%). Veja mensagens acima para detalhes.
)

popd
endlocal
exit /b %STATUS%
