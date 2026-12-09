# Scout-RedM All-in-One RTX 4090 Training & GGUF Packaging Launcher
# Usage:
#   .\train-slm.ps1 -Size 4b -Epochs 2
#   .\train-slm.ps1 -Size 2b -Epochs 2 -SkipHarvest
param(
  [ValidateSet('4b', '2b')]
  [string]$Size = '4b',
  [double]$Epochs = 2,
  [switch]$SkipHarvest,
  [switch]$SkipRlvr
)
$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$TrainDir = Join-Path $Root 'packages\slm-training'
$Py = Join-Path $TrainDir '.venv\Scripts\python.exe'

Set-Location $Root

if (-not $SkipHarvest) {
  Write-Host "`n[1/4] Harvesting 60+ official Cfx.re & RedM GitHub repos..." -ForegroundColor Cyan
  node packages/slm-training/fetch_redm_corpus.mjs
}

Write-Host "`n[2/4] Building deduplicated RedLookup + Cfx.re + RedM dataset..." -ForegroundColor Cyan
node packages/slm-training/build_dataset.mjs

Write-Host "`n[3/4] Training Scout-RedM-$Size on RTX 4090 (BF16 MuonLoRA + MiLoRA + RLVR)..." -ForegroundColor Cyan
$trainArgs = @('packages/slm-training/train_scout_qwen35.py', '--size', $Size, '--epochs', "$Epochs")
if (-not $SkipRlvr) { $trainArgs += '--rlvr' }
& $Py @trainArgs

Write-Host "`n[4/4] Converting & quantizing RedM imatrix Q4_K_M GGUF..." -ForegroundColor Cyan
& powershell -ExecutionPolicy Bypass -File (Join-Path $TrainDir 'export_gguf.ps1') -Size $Size

Write-Host "`nDone! Launch .\dev.ps1 -> Scout Agent -> RedM SLM -> Click Start!" -ForegroundColor Green
