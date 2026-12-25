param(
  [switch]$RunRegression,
  [int]$RegressionRuns = 5,
  [string]$ProbeExe = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$failures = New-Object System.Collections.Generic.List[string]
function Check([bool]$ok, [string]$name, [string]$detail = '') {
  if ($ok) { Write-Output ('PASS  ' + $name + ' ' + $detail) } else { Write-Output ('FAIL  ' + $name + ' ' + $detail); $failures.Add($name) }
}

Check (Test-Path (Join-Path $root 'docs/验收口径.md')) 'P0-01 验收口径文档存在'
Check (Test-Path (Join-Path $root 'docs/底座选型决策.md')) 'P0-04 选型决策文档存在'
Check (Test-Path (Join-Path $root 'validation/p0/route-a/README.md')) 'P0-03A 路线A记录存在'
Check (Test-Path (Join-Path $root 'validation/p0/route-b/README.md')) 'P0-03B 路线B记录存在'
Check (Test-Path (Join-Path $root 'game/src/p0_probe.rs')) '可运行骨架 game/ 存在'
Check (Test-Path (Join-Path $root 'game/Cargo.toml')) 'game/Cargo.toml 存在'
Check (Test-Path (Join-Path $root '试玩P0.cmd')) '试玩入口存在'

# P0-02 static baseline
$baselinePath = Join-Path $root 'validation/p0/baseline/wt_static_baseline.json'
$baselineOk = $false; $altCount = 0; $totalRounds = 0
if (Test-Path $baselinePath) {
  $b = Get-Content $baselinePath -Raw -Encoding UTF8 | ConvertFrom-Json
  $altCount = @($b.performance_table).Count; $totalRounds = [int]$b.armament.total_rounds
  $baselineOk = ($altCount -eq 10 -and $totalRounds -eq 1686 -and $b.armament.shot_freq_per_second -eq 12.5)
}
Check $baselineOk 'P0-02 P-40E 静态权威基线完整（10 高度 + 12.5rps + 1686 发）' ('alts=' + $altCount + ' rounds=' + $totalRounds)
Check (Test-Path (Join-Path $root 'artifacts/local-only/p0-baseline/p-40e-performance.blk')) 'P0-02 本机原始提取物在位'

# P0-03A decoded log evidence
$logA = Join-Path $root 'validation/p0/route-a/elevated-session.decoded.log'
$routeAOk = $false; $readyLine = ''
if (Test-Path $logA) {
  $hit = Select-String -Path $logA -Pattern '22\.22 SQRL WTOFFLINE hangar model current=us_m2a4 loaded=us_m2a4 ready=true' | Select-Object -First 1
  $hit2 = Select-String -Path $logA -Pattern '15\.89 \[D\]  hangar loaded' | Select-Object -First 1
  $routeAOk = ($null -ne $hit -and $null -ne $hit2)
  if ($hit) { $readyLine = $hit.Line.Trim() }
}
Check $routeAOk 'P0-03A 日志显示 15.89s 机库场景加载、22.22s 机库 ready' $readyLine

# P0-03B timing
$sumB = Join-Path $root 'validation/p0/route-b/summary.json'
$rbOk = $false; $rbDetail = ''
if (Test-Path $sumB) {
  $s = Get-Content $sumB -Raw -Encoding UTF8 | ConvertFrom-Json
  if ($s.valid_timing_runs -gt 0) {
    $rbOk = ([double]$s.control_armed_ms.max -le 10000.0)
    $rbDetail = ('runs=' + $s.valid_timing_runs + ' max_ms=' + $s.control_armed_ms.max + ' p95_ms=' + $s.control_armed_ms.p95)
  }
}
Check $rbOk 'P0-03B 路线B CONTROL_ARMED ≤10s（开发机）' $rbDetail

# optional live launch regression
if ($RunRegression) {
  if ([string]::IsNullOrWhiteSpace($ProbeExe)) { $ProbeExe = Join-Path $root 'game\target\release\openthunder.exe' }
  if (-not (Test-Path -LiteralPath $ProbeExe)) {
    Check $false 'P0-05 回归可执行文件存在' $ProbeExe
  } else {
    $outDir = Join-Path $root 'validation/p0/skeleton/runs'
    & (Join-Path $PSScriptRoot 'regression.ps1') -Exe $ProbeExe -OutDir $outDir -Runs $RegressionRuns -GameArgs '--p0-probe --p0-exit-after 3' -TimeoutSeconds 15 -BudgetMs 10000 | ForEach-Object { Write-Output $_ }
    $code = $LASTEXITCODE
    Check ($code -eq 0) 'P0-05 启动回归全部在 10s 内完成' ('runs=' + $RegressionRuns)
  }
}

Write-Output ''
if ($failures.Count -eq 0) { Write-Output 'P0 VERIFY: PASS'; exit 0 } else { Write-Output ('P0 VERIFY: FAIL -> ' + ($failures -join ', ')); exit 1 }
