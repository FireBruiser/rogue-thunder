param(
  [Parameter(Mandatory=$true)][string]$Exe,
  [Parameter(Mandatory=$true)][string]$OutDir,
  [string]$Label = 'run',
  [string]$GameArgs = '--p0-probe --p0-exit-after 30',
  [int]$TimeoutSeconds = 45
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$stdout = Join-Path $OutDir ($Label + '.stdout.log')
$stderr = Join-Path $OutDir ($Label + '.stderr.log')
$exeDir = Split-Path -Parent $Exe
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath $Exe -ArgumentList $GameArgs -WorkingDirectory $exeDir -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru -WindowStyle Normal
if (-not $p.WaitForExit($TimeoutSeconds * 1000)) {
  Write-Output ('TIMEOUT after ' + $TimeoutSeconds + 's; killing pid ' + $p.Id)
  try { $p.Kill($true) } catch { try { $p.Kill() } catch {} }
  $timedOut = $true
} else { $timedOut = $false }
$sw.Stop()
$lines = @()
if (Test-Path -LiteralPath $stdout) { $lines = @(Get-Content -LiteralPath $stdout -Encoding UTF8) }
$events = @()
foreach ($item in $lines) {
  $rawLine = [string]$item
  if ($rawLine -match '^\[P0\]\s+([A-Z_]+)\s+t_ms=([0-9.]+)') {
    $eventName = [string]$Matches[1]
    $eventTime = [double]$Matches[2]
    $events += [pscustomobject]@{ event = $eventName; t_ms = $eventTime; raw = $rawLine }
  }
}
$control = $events | Where-Object { $_.event -eq 'CONTROL_ARMED' } | Select-Object -First 1
$result = [ordered]@{
  label = $Label
  exe = $Exe
  args = $GameArgs
  timestamp_utc = (Get-Date).ToUniversalTime().ToString('o')
  exit_code = if ($timedOut) { $null } else { $p.ExitCode }
  timed_out = $timedOut
  wall_ms = [math]::Round($sw.Elapsed.TotalMilliseconds, 1)
  control_armed_ms = if ($control) { [math]::Round($control.t_ms, 1) } else { $null }
  events = $events
  stdout_log = $stdout
  stderr_log = $stderr
}
$result | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $OutDir ($Label + '.result.json')) -Encoding UTF8
Write-Output ('EXIT=' + $result.exit_code + ' timed_out=' + $timedOut + ' wall_ms=' + $result.wall_ms + ' control_armed_ms=' + $result.control_armed_ms)
$events | ForEach-Object { Write-Output ('  ' + $_.raw) }
Write-Output '--- non-marker stdout tail ---'
$lines | Where-Object { $_ -notmatch '^\[P0\]' } | Select-Object -Last 12 | ForEach-Object { Write-Output $_ }
if ((Test-Path -LiteralPath $stderr) -and ((Get-Item $stderr).Length -gt 0)) { Write-Output '--- stderr tail ---'; Get-Content -LiteralPath $stderr -Encoding UTF8 -Tail 12 | ForEach-Object { Write-Output $_ } }
