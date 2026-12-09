# Scout-RedM GGUF Conversion + RedM Imatrix Calibration + Q4_K_M Quantization
# Converts merged BF16 HuggingFace weights -> F16 GGUF -> RedM-calibrated imatrix -> Q4_K_M GGUF
# and installs straight into %LOCALAPPDATA%\scout-ide\models\ for instant Scout IDE pickup!
param(
  [ValidateSet('4b', '2b')]
  [string]$Size = '4b'
)
$ErrorActionPreference = 'Stop'

$TrainingDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$Py = Join-Path $TrainingDir '.venv\Scripts\python.exe'
$LlamaBin = Join-Path $env:LOCALAPPDATA 'scout-ide\bin'
$ModelsDir = Join-Path $env:LOCALAPPDATA 'scout-ide\models'
New-Item -ItemType Directory -Path $ModelsDir -Force | Out-Null

$Slug = if ($Size -eq '4b') { 'scout-1' } else { 'scout-1-lite' }
$MergedDir = Join-Path $TrainingDir "merged\$Slug-bf16"
if (-not (Test-Path $MergedDir)) {
  throw "Merged BF16 model not found at $MergedDir. Run train_scout_qwen35.py --size $Size first."
}

# Ensure convert_hf_to_gguf.py + conversion/ + gguf-py are available (shallow sparse clone if missing)
$LlamaRepo = Join-Path $TrainingDir 'llama_cpp_convert'
if (-not (Test-Path (Join-Path $LlamaRepo 'conversion'))) {
  if (Test-Path $LlamaRepo) { Remove-Item -Recurse -Force $LlamaRepo }
  git clone --depth 1 --filter=blob:none --sparse https://github.com/ggml-org/llama.cpp.git $LlamaRepo
  if ($LASTEXITCODE -ne 0) { throw "git clone llama.cpp failed" }
  git -C $LlamaRepo sparse-checkout set --no-cone convert_hf_to_gguf.py conversion gguf-py
  if ($LASTEXITCODE -ne 0) { throw "git sparse-checkout failed" }
}
$env:PYTHONPATH = "$(Join-Path $LlamaRepo 'gguf-py');$LlamaRepo"

$F16Gguf = Join-Path $TrainingDir "merged\$Slug-f16.gguf"
$CalibTxt = Join-Path $TrainingDir "merged\redm_imatrix_calib.txt"
$ImatrixDat = Join-Path $TrainingDir "merged\$Slug.imatrix"
$OutGguf = Join-Path $ModelsDir "$Slug-q4_k_m.gguf"
$OutMmproj = Join-Path $ModelsDir "$Slug-mmproj-f16.gguf"

Write-Host "[1/5] Converting BF16 HF weights -> F16 GGUF..."
& $Py (Join-Path $LlamaRepo 'convert_hf_to_gguf.py') $MergedDir --outtype f16 --outfile $F16Gguf
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $F16Gguf)) { throw "F16 GGUF conversion failed" }

Write-Host "[2/5] Exporting untouched vision mmproj -> $OutMmproj ..."
& $Py (Join-Path $LlamaRepo 'convert_hf_to_gguf.py') $MergedDir --mmproj --outtype f16 --outfile $OutMmproj
if ($LASTEXITCODE -ne 0) {
  Write-Warning "mmproj export skipped (exit $LASTEXITCODE)"
}

Write-Host "[3/5] Building RedM Lua/Native imatrix calibration text from eval split..."
& $Py -c "import json; rows=[json.loads(l)['messages'] for l in open(r'$TrainingDir\scout_redm_eval.jsonl',encoding='utf-8')][:180]; open(r'$CalibTxt','w',encoding='utf-8').write('\n\n'.join(m['content'] for r in rows for m in r[1:]))"
if ($LASTEXITCODE -ne 0) { throw "Calibration text generation failed" }

Write-Host "[4/5] Computing RedM importance matrix (llama-imatrix.exe on RTX 4090)..."
& (Join-Path $LlamaBin 'llama-imatrix.exe') -m $F16Gguf -f $CalibTxt -o $ImatrixDat -ngl 99 --chunks 64
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $ImatrixDat)) { throw "llama-imatrix failed" }

Write-Host "[5/5] Quantizing to Kyber-grade Q8_0-pinned imatrix Q4_K_M -> $OutGguf ..."
& (Join-Path $LlamaBin 'llama-quantize.exe') `
  --imatrix $ImatrixDat `
  --output-tensor-type Q6_K `
  --token-embedding-type Q6_K `
  --tensor-type "attn_q|attn_k|attn_v|attn_output|attn_qkv|attn_gate=Q8_0" `
  --tensor-type "ssm_out|ssm_alpha|ssm_beta=Q8_0" `
  $F16Gguf $OutGguf Q4_K_M
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $OutGguf)) { throw "llama-quantize failed" }

Remove-Item -Force $F16Gguf -ErrorAction SilentlyContinue
Write-Host "`n[Scout-RedM] Ready! Installed at: $OutGguf"
Write-Host "Open Scout IDE (.\dev.ps1) -> Scout Agent -> RedM SLM -> Click Start!"
