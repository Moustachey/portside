# Portside: full local test run on Windows (for developing Portside only).
#
# Copies the repo to a local folder (so builds never write into a shared or
# synced copy), checks the build tools, then runs every check CI runs, builds
# a debug app, starts it for a short smoke test and collects its log.
#
# Results: %USERPROFILE%\portside-test\test-results\ (summary.txt, run.log,
# portside.log). Nothing outside %USERPROFILE%\portside-test is changed,
# apart from the app's own data and log folders, which the debug build
# creates (scripts\cleanup\cleanup-windows.ps1 removes them).
#
# Usage: double-click scripts\dev\test-windows.cmd, or run
#   powershell -ExecutionPolicy Bypass -File scripts\dev\test-windows.ps1 [-SkipBuild] [-AppOnly]
# -AppOnly skips the checks and only builds and starts the app (fastest).

param([switch]$SkipBuild, [switch]$AppOnly)

$ErrorActionPreference = "Continue"
$source = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$dest = Join-Path $env:USERPROFILE "portside-test"
$results = Join-Path $dest "test-results"
New-Item -ItemType Directory -Force -Path $results | Out-Null
$summary = Join-Path $results "summary.txt"
Set-Content -Path $summary -Value "Portside Windows test run $(Get-Date -Format s)"
Start-Transcript -Path (Join-Path $results "run.log") -Force | Out-Null

function Note($text) { Write-Host $text; Add-Content -Path $summary -Value $text }

function Step($name, [scriptblock]$block) {
  Write-Host ""
  Write-Host "=== $name ==="
  $global:LASTEXITCODE = 0
  $started = Get-Date
  # 2>&1 so tool errors (cargo, rustc) land in run.log too.
  try { & $block 2>&1 | ForEach-Object { "$_" } | Out-Host; $code = $LASTEXITCODE } catch { Write-Host $_; $code = 1 }
  $secs = [int]((Get-Date) - $started).TotalSeconds
  if ($code -eq 0) { Note "PASS  $name ($secs s)" } else { Note "FAIL  $name (exit $code, $secs s)" }
  return ($code -eq 0)
}

# 1. Copy the repo (keeps node_modules and target in the copy between runs).
Note "Source: $source"
Note "Copy:   $dest"
# Close a debug app left open by an earlier run: Windows locks its files.
$exe = Join-Path $dest "src-tauri\target\debug\portside.exe"
Get-Process portside -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Stop-Process -Force
robocopy $source $dest /MIR /XD node_modules target dist .git gen test-results /XF .DS_Store /NFL /NDL /NJH /NJS /NP | Out-Null
if ($LASTEXITCODE -ge 8) { Note "FAIL  copy repo (robocopy $LASTEXITCODE)"; Stop-Transcript | Out-Null; exit 1 }
# Files from a network share can arrive read-only, which stops the build
# from rewriting them.
attrib -R "$dest\*" /S /D 2>&1 | Out-Null
Set-Location $dest

# 2. Tools (add rustup's folder: apps started before Rust was installed
# don't have it on PATH yet)
$cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
if ((Test-Path $cargoBin) -and ($env:Path -notlike "*$cargoBin*")) { $env:Path = "$cargoBin;$env:Path" }
Note ""
Note "Tools:"
$missing = @()
foreach ($t in @("node", "npm", "cargo", "rustc")) {
  $cmd = Get-Command $t -ErrorAction SilentlyContinue
  if ($cmd) { Note ("  {0,-6} {1}" -f $t, ((& $t --version) -join " ")) } else { Note "  $t     MISSING"; $missing += $t }
}
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$msvc = $null
if (Test-Path $vswhere) { $msvc = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath }
if ($msvc) { Note "  MSVC   $msvc" } else { Note "  MSVC   MISSING (Visual Studio Build Tools with 'Desktop development with C++')"; $missing += "msvc" }
$wv = Get-ItemProperty -Path "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" -ErrorAction SilentlyContinue
Note ("  WebView2 " + $(if ($wv) { $wv.pv } else { "not found (Windows 11 normally has it)" }))
$wsl = (wsl.exe --status 2>&1 | Out-String) -replace "`0", ""
Note ("  WSL    " + $(if ($LASTEXITCODE -eq 0) { "installed" } else { "not installed or not enabled" }))
$ddev = Get-Command ddev -ErrorAction SilentlyContinue
Note ("  DDEV   " + $(if ($ddev) { $ddev.Source } else { "not on PATH (fine: Portside can install its own)" }))
if ($missing.Count -gt 0) {
  Note ""
  Note "Missing build tools: $($missing -join ', '). Install them, then run this again."
  Stop-Transcript | Out-Null
  exit 1
}

# 3. Checks (same as CI). npm ci only when the lock file changed.
Note ""
Note "Checks:"
$lockStamp = Join-Path $results "package-lock.sha256"
$lockHash = (Get-FileHash (Join-Path $dest "package-lock.json")).Hash
$fresh = (Test-Path (Join-Path $dest "node_modules")) -and (Test-Path $lockStamp) -and ((Get-Content $lockStamp) -eq $lockHash)
if ($fresh) { $ok = $true; Note "SKIP  npm ci (packages unchanged)" }
else { $ok = Step "npm ci" { npm ci --no-audit --no-fund }; if ($ok) { Set-Content $lockStamp $lockHash } }
if ($AppOnly) { Note "SKIP  checks (-AppOnly)" }
if ($AppOnly -and $ok) { Step "npm run build" { npm run build } | Out-Null }
if (-not $AppOnly) {
if ($ok) {
  Step "npm run check" { npm run check } | Out-Null
  Step "npm test" { npm test } | Out-Null
  Step "npm run build" { npm run build } | Out-Null
}
Push-Location src-tauri
Step "cargo fmt --check" { cargo fmt --check } | Out-Null
Step "cargo clippy" { cargo clippy --all-targets -- -D warnings } | Out-Null
Step "cargo test" { cargo test } | Out-Null
Pop-Location
}

# 4. Debug app build and smoke test (debug builds always use the DDEV sandbox).
if (-not $SkipBuild) {
  $built = Step "tauri build --debug" { npx tauri build --debug --no-bundle }
  if ($built -and (Test-Path $exe)) {
    Get-Process portside -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Stop-Process -Force
    $logDir = Join-Path $env:LOCALAPPDATA "app.getportside.portside\logs"
    $log = Join-Path $logDir "portside.log"
    $before = if (Test-Path $log) { (Get-Content $log).Count } else { 0 }
    $app = Start-Process -FilePath $exe -PassThru
    Start-Sleep -Seconds 20
    $alive = -not $app.HasExited
    Note ("{0}  app starts and stays open for 20 s" -f $(if ($alive) { "PASS" } else { "FAIL" }))
    Note "  The app is left open for you to try. Close it when done."
    if (Test-Path $log) {
      $new = Get-Content $log | Select-Object -Skip $before
      $new | Set-Content (Join-Path $results "portside.log")
      $errors = @($new | Where-Object { $_ -match "\]\[ERROR\]" })
      Note ("{0}  no errors in portside.log ({1} new lines, {2} errors)" -f $(if ($errors.Count -eq 0) { "PASS" } else { "FAIL" }), $new.Count, $errors.Count)
      if ($errors.Count -gt 0) { $errors | Select-Object -First 10 | ForEach-Object { Note "    $_" } }
    } else {
      Note "FAIL  no portside.log at $log"
    }
  }
}

Note ""
$fails = @(Get-Content $summary | Where-Object { $_ -like "FAIL*" }).Count
Note $(if ($fails -eq 0) { "All passed." } else { "$fails failed. Send test-results\summary.txt and run.log." })
Stop-Transcript | Out-Null
Write-Host ""
Write-Host "Results: $results"
