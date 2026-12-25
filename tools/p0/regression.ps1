param(
  [Parameter(Mandatory=$true)][string]$Exe,
  [Parameter(Mandatory=$true)][string]$OutDir,
  [int]$Runs = 5,
  [string]$GameArgs = '--p0-probe --p0-exit-after 3',
  [int]$TimeoutSeconds = 15,
  [double]$BudgetMs = 10000.0,
  [string]$LabelPrefix = 'reg'
)
$ErrorActionPreference = 'Stop'
$runner = Join-Path $PSScriptRoot 'run_probe.ps1'
$summarizer = Join-Path $PSScriptRoot 'summarize_probe.py'
$python = 'C:\Python314\python.exe'
if (-not (Test-Path -LiteralPath $Exe)) { throw "Missing probe exe: $Exe" }
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$started = Get-Date
for ($i = 1; $i -le $Runs; $i++) {
  $label = ('{0}-{1:d2}' -f $LabelPrefix, $i)
  Write-Output ("[regression] run $i/$Runs -> $label")
  & $runner -Exe $Exe -OutDir $OutDir -Label $label -GameArgs $GameArgs -TimeoutSeconds $TimeoutSeconds | Out-Null
  Start-Sleep -Milliseconds 350
}
& $python -X utf8 $summarizer $OutDir
if ($LASTEXITCODE -ne 0) { throw 'Probe summary failed.' }
$summary = Get-Content -LiteralPath (Join-Path $OutDir 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$timings = @($summary.runs | ForEach-Object { $_.control_armed_ms })
$bad = @($summary.runs | Where-Object { $null -eq $_.control_armed_ms -or $_.control_armed_ms -gt $BudgetMs })
$allTimed = ($summary.valid_timing_runs -eq $summary.run_count -and $summary.run_count -eq $Runs)
$pass = $allTimed -and ($bad.Count -eq 0)
Write-Output ('[regression] runs=' + $summary.run_count + ' valid=' + $summary.valid_timing_runs + ' budget_ms=' + $BudgetMs + ' PASS=' + $pass)
if ($summary.control_armed_ms) { Write-Output ('[regression] control_armed_ms=' + ($summary.control_armed_ms | ConvertTo-Json -Compress)) }
if (-not $pass) { exit 1 }
exit 0
