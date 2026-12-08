# Prepara un PC Windows per compilare Thak Library (19/11/2026). Una volta sola.
#
#   powershell -ExecutionPolicy Bypass -File tools\prepara.ps1            installa tutto con winget e scarica i modelli
#   powershell -ExecutionPolicy Bypass -File tools\prepara.ps1 -Scarica   in più salva gli installer in strumenti\
#                                                                         (da copiare insieme al progetto su un PC senza internet)
#
# Cosa serve e perché:
#   Visual Studio Build Tools (C++)  compilatore e linker di Rust e di whisper.cpp
#   Rust (rustup)                    il backend
#   Node.js LTS                      il frontend e gli script in tools\
#   CMake, Ninja                     compilano whisper.cpp (riconoscimento vocale sul PC)
#   LLVM                             libclang, per generare i binding di whisper.cpp
#   Vulkan SDK                       whisper.cpp sulla scheda video (chiede i permessi di amministratore)
# Poi i modelli vocali: Vosk per il telefono (~50 MB) e Whisper + Silero per il PC (~575 MB).
param([switch]$Scarica)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$winget = (Get-Command winget -ErrorAction SilentlyContinue).Source
if (-not $winget) { $winget = "$env:LOCALAPPDATA\Microsoft\WindowsApps\winget.exe" }
if (-not (Test-Path $winget)) { throw "winget non trovato: installa 'Programma di installazione app' dal Microsoft Store" }

$pacchetti = @(
  @{ id = "Microsoft.VisualStudio.2022.BuildTools"; extra = @("--override", "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended") },
  @{ id = "Rustlang.Rustup" },
  @{ id = "OpenJS.NodeJS.LTS" },
  @{ id = "Kitware.CMake" },
  @{ id = "Ninja-build.Ninja" },
  @{ id = "LLVM.LLVM" },
  @{ id = "KhronosGroup.VulkanSDK" }
)
$accordi = @("--accept-source-agreements", "--accept-package-agreements", "--disable-interactivity")

foreach ($p in $pacchetti) {
  $gia = & $winget list --id $p.id -e @accordi 2>$null | Select-String -SimpleMatch $p.id
  if ($gia) { Write-Host "$($p.id): già installato" }
  else {
    Write-Host "$($p.id): installo…"
    $a = @("install", "--id", $p.id, "-e", "--silent") + $accordi
    if ($p.extra) { $a += $p.extra }
    & $winget @a
    if ($LASTEXITCODE -ne 0) { Write-Warning "$($p.id): winget ha risposto $LASTEXITCODE" }
  }
  if ($Scarica) {
    $dest = Join-Path $root "strumenti\$($p.id)"
    New-Item -ItemType Directory -Force $dest | Out-Null
    & $winget download --id $p.id -e -d $dest @accordi | Out-Null
    Write-Host "  installer salvato in strumenti\$($p.id)"
  }
}

# il PATH aggiornato da winget vale per le shell nuove: lo si rilegge per i passi seguenti
$env:Path = [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [Environment]::GetEnvironmentVariable("Path", "User")

Push-Location $root
try {
  if (-not (Test-Path "node_modules")) { npm install }
  node tools\modello-voce.mjs
  node tools\modello-whisper.mjs
} finally { Pop-Location }

Write-Host ""
Write-Host "Pronto. Apri un terminale NUOVO (per il PATH) e:"
Write-Host "  npm run tauri dev     sviluppo"
Write-Host "  npm run installer     installer completo, copiato in installer\"
