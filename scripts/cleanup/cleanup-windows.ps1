# Portside cleanup for Windows.
#
# Removes Portside and everything it created: the app, its settings, logs,
# caches, the tools it downloaded, and the test sites it made in its DDEV
# sandbox, and its built-in engine (the WSL system named "Portside"). It does
# NOT touch your own DDEV setup (~\.ddev and your own projects), Docker apps,
# your other WSL systems, Docker images or HTTPS certificates unless you ask
# (see -RemoveHttpsCa).
#
# Usage (in PowerShell):
#   powershell -ExecutionPolicy Bypass -File cleanup-windows.ps1
#   ... -DryRun              only show what it would do
#   ... -Yes                 no questions (keeps site folders)
#   ... -DeleteSiteFolders   also delete the sandbox sites' files
#   ... -RemoveHttpsCa       also remove the HTTPS certificate authority that
#                            Portside's own mkcert installed (affects every
#                            DDEV site on this computer; test machines only)

param(
  [switch]$DryRun,
  [switch]$Yes,
  [switch]$DeleteSiteFolders,
  [switch]$RemoveHttpsCa
)

$ErrorActionPreference = "Continue"
$Id = "app.getportside.portside"
$Roaming = Join-Path $env:APPDATA $Id
$Local = Join-Path $env:LOCALAPPDATA $Id
$Sandbox = Join-Path $Roaming "ddev-sandbox"

function Say($t) { Write-Host $t }
function Confirm($q) {
  if ($Yes -or $DryRun) { return $true }
  $r = Read-Host "$q [y/N]"
  return $r -match '^[Yy]$'
}
function Remove-Path($p) {
  if (-not (Test-Path -LiteralPath $p)) { return }
  Say "  remove $p"
  if (-not $DryRun) { Remove-Item -LiteralPath $p -Recurse -Force -ErrorAction SilentlyContinue }
}

Say "Portside cleanup (Windows)"
Say ""
if (-not (Confirm "Remove Portside and everything it created?")) { Say "Nothing changed."; exit 0 }

Say "1. Quitting Portside"
if (-not $DryRun) { Get-Process -Name "portside" -ErrorAction SilentlyContinue | Stop-Process -Force }

Say "2. Removing sites Portside created (in its sandbox)"
$Ddev = Join-Path $Local "bin\ddev.exe"
if (-not (Test-Path $Ddev)) { $Ddev = (Get-Command ddev -ErrorAction SilentlyContinue).Source }
if (-not (Test-Path $Sandbox)) {
  Say "  no sandbox found, skipping"
} elseif (-not $Ddev) {
  Say "  DDEV not found, skipping (the sandbox folder is still removed below)"
} else {
  $env:DDEV_XDG_CONFIG_HOME = $Sandbox
  try {
    # DDEV may print warning lines first; use the JSON line with "raw".
    $ver = (& $Ddev version -j 2>$null | Where-Object { $_ -match '"raw"' } | Select-Object -Last 1 | ConvertFrom-Json).raw
    $reported = $ver.'global-ddev-dir'
  } catch { $reported = $null }
  $expected = (Join-Path $Sandbox "ddev")
  # DDEV may report "/c/Users/..." instead of "C:\Users\...".
  $norm = { param($p) if ($p) { ($p -replace '^/([a-zA-Z])/', '$1:/').Replace('/', '\').TrimEnd('\').ToLower() } }
  # Safety: only continue if DDEV really uses the sandbox, never your ~\.ddev.
  if ((& $norm $reported) -eq (& $norm $expected)) {
    # Only sites Portside created itself are deleted. Sites you added from
    # your own folders are just forgotten (the sandbox folder is removed
    # below); their files and databases are never touched. Never use
    # `ddev list` here: it also shows every running site on the computer.
    $sites = @()
    $createdFile = Join-Path $Roaming "created-sites.json"
    if (Test-Path $createdFile) {
      try { $sites = @(Get-Content $createdFile -Raw | ConvertFrom-Json) } catch {}
    }
    if (-not $sites) { Say "  no sites created by Portside" }
    foreach ($s in $sites) {
      Say "  ddev delete $($s.name)"
      if (-not $DryRun) { & $Ddev delete --omit-snapshot --yes $s.name }
    }
    if ($sites) {
      Say "  site folders:"; $sites | ForEach-Object { Say "    $($_.approot)" }
      if ($DeleteSiteFolders -or ((-not $Yes) -and (Confirm "  Delete these site folders too?"))) {
        $sites | ForEach-Object { Remove-Path $_.approot }
      } else { Say "  kept site folders" }
    }
  } else {
    Say "  DDEV isn't using the sandbox (needs DDEV 1.25.3+; reported: $reported)."
    Say "  Skipping site removal so your own DDEV projects are never touched."
  }
  Remove-Item Env:\DDEV_XDG_CONFIG_HOME -ErrorAction SilentlyContinue
}

if ($RemoveHttpsCa) {
  $mkcert = Join-Path $Local "bin\mkcert.exe"
  if (Test-Path $mkcert) {
    Say "  removing the HTTPS certificate authority installed by Portside's mkcert"
    if (-not $DryRun) { & $mkcert -uninstall }
  }
}

Say "3. Removing Portside's built-in engine (its own WSL system, if set up)"
# Only the distro named exactly "Portside". Your other WSL systems are untouched.
$wslExe = "$env:SystemRoot\System32\wsl.exe"
$distros = @()
if (Test-Path $wslExe) {
  $distros = @((& $wslExe --list --quiet 2>$null | Out-String) -replace "`0", "" -split "`r?`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ })
}
if ($distros -contains "Portside") {
  Say "  wsl --unregister Portside (deletes its sites and databases inside it)"
  if (-not $DryRun) { & $wslExe --unregister Portside | Out-Null }
} else {
  Say "  not set up, skipping"
}

Say "4. Uninstalling the app"
$keys = @(
  "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*",
  "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*",
  "HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*"
)
$apps = Get-ItemProperty $keys -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -eq "Portside" }
if (-not $apps) { Say "  not installed (nothing to uninstall)" }
foreach ($a in $apps) {
  $cmd = $a.QuietUninstallString; if (-not $cmd) { $cmd = $a.UninstallString }
  Say "  running uninstaller: $cmd"
  if (-not $DryRun) {
    if ($cmd -match 'msiexec') {
      $code = [regex]::Match($cmd, '\{[0-9A-Fa-f-]+\}').Value
      Start-Process msiexec.exe -ArgumentList "/x", $code, "/qn" -Wait
    } else {
      $exe = $cmd.Trim('"').Split('"')[0]
      Start-Process -FilePath $exe -ArgumentList "/S" -Wait
    }
  }
}

Say "5. Removing settings, data, logs and caches"
Remove-Path $Roaming
Remove-Path $Local

# Admin logins and licence keys Portside saved in Windows Credential Manager.
$creds = cmdkey /list 2>$null | Select-String -Pattern "Target:.*$([regex]::Escape($Id))" | ForEach-Object { ($_ -replace '.*Target:\s*(LegacyGeneric:target=)?', '').Trim() }
foreach ($c in $creds) {
  Say "  remove saved admin login $c"
  if (-not $DryRun) { cmdkey /delete:$c | Out-Null }
}

# Site addresses Portside added to the hosts file (lines ending "# added by Portside").
$hostsFile = "$env:windir\System32\drivers\etc\hosts"
$ours = Get-Content $hostsFile -ErrorAction SilentlyContinue | Where-Object { $_ -match '# added by Portside$' }
if ($ours) {
  Say "  remove site addresses Portside added to the hosts file (Windows asks for permission):"
  $ours | ForEach-Object { Say "    $_" }
  if (-not $DryRun) {
    $cmd = "(Get-Content '$hostsFile') | Where-Object { `$_ -notmatch '# added by Portside`$' } | Set-Content -Encoding ascii '$hostsFile'"
    Start-Process powershell.exe -ArgumentList '-NoProfile', '-Command', $cmd -Verb RunAs -Wait
  }
}

# The built-in engine's HTTPS authority, trusted for this Windows user
# (its subject says portside@, so your own mkcert authority is left alone).
$ours = Get-ChildItem Cert:\CurrentUser\Root -ErrorAction SilentlyContinue | Where-Object { $_.Subject -like '*OU=portside@*' }
foreach ($c in $ours) {
  Say "  remove trusted certificate $($c.Subject)"
  if (-not $DryRun) { Remove-Item -LiteralPath $c.PSPath -ErrorAction SilentlyContinue }
}

# The hosts helper: a scheduled task and its admin-only folder.
$helperDir = "$env:ProgramData\Portside"
$hasTask = $null -ne (Get-ScheduledTask -TaskPath '\Portside\' -TaskName 'HostsHelper' -ErrorAction SilentlyContinue)
if ($hasTask -or (Test-Path $helperDir)) {
  Say "  remove the hosts helper (scheduled task \Portside\HostsHelper and $helperDir; Windows asks for permission)"
  if (-not $DryRun) {
    $cmd = "Unregister-ScheduledTask -TaskPath '\Portside\' -TaskName 'HostsHelper' -Confirm:`$false -ErrorAction SilentlyContinue; Remove-Item -LiteralPath '$helperDir' -Recurse -Force -ErrorAction SilentlyContinue; `$s = New-Object -ComObject Schedule.Service; `$s.Connect(); try { `$s.GetFolder('\').DeleteFolder('Portside', 0) } catch {}"
    Start-Process powershell.exe -ArgumentList '-NoProfile', '-Command', $cmd -Verb RunAs -Wait
  }
}
$requestDir = "$env:LOCALAPPDATA\Portside"
foreach ($f in @("hosts-request.txt", "hosts-done.txt")) {
  $p = Join-Path $requestDir $f
  if (Test-Path $p) { Say "  remove $p"; if (-not $DryRun) { Remove-Item -LiteralPath $p -Force } }
}
if ((Test-Path $requestDir) -and -not (Get-ChildItem $requestDir -Force)) {
  if (-not $DryRun) { Remove-Item -LiteralPath $requestDir -Force }
}

Say ""
Say "Done. Not touched: ~\.ddev and your own DDEV projects, Docker, WSL, Docker images."
