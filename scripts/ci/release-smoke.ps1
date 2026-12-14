# Release smoke test for Scoop (Windows): PROVE the published bucket installs this
# release and that it compiles, links and runs both flavors on a fresh machine.
# The POSIX channels live in release-smoke.sh, which explains why these exist.
# Usage: release-smoke.ps1 -Version 1.2.3 -Commit <sha>
param(
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $Commit
)
$ErrorActionPreference = 'Stop'
$short = $Commit.Substring(0, 8)
$expected = 'smoke 5'

function Fail([string] $message) {
    Write-Output "::error title=Release smoke (scoop)::$message"
    exit 1
}

# Scoop from a pinned installer commit, then the published bucket.
$installer = Join-Path $env:RUNNER_TEMP 'scoop-install.ps1'
$scoopRoot = Join-Path $env:RUNNER_TEMP 'scoop'
Invoke-WebRequest 'https://raw.githubusercontent.com/ScoopInstaller/Install/e983215f03f87e63e341337fe106fb5fc9c35bd1/install.ps1' -OutFile $installer
& $installer -RunAsAdmin -ScoopDir $scoopRoot
if ($LASTEXITCODE -ne 0) { Fail "Scoop bootstrap exited $LASTEXITCODE" }
$env:Path = "$scoopRoot\shims;$env:Path"
scoop bucket add nimblesite https://github.com/Nimblesite/scoop-bucket
if ($LASTEXITCODE -ne 0) { Fail "scoop bucket add exited $LASTEXITCODE" }
scoop install osprey
if ($LASTEXITCODE -ne 0) { Fail "scoop install osprey exited $LASTEXITCODE" }

# `osprey --version` must name this release's version and commit.
$about = @(& osprey --version)
if ($about[0] -cne "osprey $Version") { Fail "osprey --version printed: $($about -join ' | ')" }
if (-not $about[1].StartsWith("commit $short")) { Fail "osprey --version names $($about[1]), want commit $short" }
Write-Output "ok: Scoop installed osprey $Version commit $short"

# Both flavors compile, link and run with exact output, through the Scoop shim.
$dir = Join-Path $env:RUNNER_TEMP 'osprey-smoke'
New-Item -ItemType Directory -Force $dir | Out-Null
Set-Content (Join-Path $dir 'smoke.osp') "let greeting = `"smoke`"`nprint(`"`${greeting} `${2 + 3}`")"
Set-Content (Join-Path $dir 'smoke.ospml') "greeting = `"smoke`"`nprint `"`${greeting} `${2 + 3}`""
foreach ($program in 'smoke.osp', 'smoke.ospml') {
    $actual = (& osprey (Join-Path $dir $program) --run --quiet) -join "`n"
    if ($LASTEXITCODE -ne 0) { Fail "$program exited $LASTEXITCODE" }
    if ($actual -cne $expected) { Fail "$program printed '$actual', want '$expected'" }
    Write-Output "ok: $program ran"
}
