<#
Wrapper local para permitir execução a partir de rust_core.

Encaminha para o script raiz do workspace.
#>

param(
  [string]$ProjectDir = "Y:\projetos\ZivyarQuantFx_Workspace\rust_core",
  [string]$CargoTargetDir = "$env:USERPROFILE\cargo-targets\zivyar",
  [switch]$WaitForExit
)

$rootScript = Join-Path -Path (Split-Path -Parent $PSScriptRoot) -ChildPath 'build_and_run_windows.ps1'
if (-not (Test-Path $rootScript)) {
  Write-Error "Script raiz não encontrado em: $rootScript"
  exit 1
}

$forwardArgs = @(
  '-ExecutionPolicy', 'Bypass',
  '-File', $rootScript,
  '-ProjectDir', $ProjectDir,
  '-CargoTargetDir', $CargoTargetDir
)

if ($WaitForExit) {
  $forwardArgs += '-WaitForExit'
}

& powershell @forwardArgs
exit $LASTEXITCODE