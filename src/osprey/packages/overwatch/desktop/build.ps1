# Builds the Overwatch Osprey Native Desktop app on Windows using WinUI 3 (`hosts/winui`).
param(
    [string] $OspreyBin = "",
    [string] $HostsRoot = $env:OSPREY_NATIVE_HOSTS
)
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..\..\..\..\..")).Path
if (-not $OspreyBin) { $OspreyBin = Join-Path $RepoRoot "target\release\osprey.exe" }
$UiDir = Join-Path $RepoRoot "src\osprey\packages\overwatch\ui"
$CliDir = Join-Path $RepoRoot "src\osprey\packages\overwatch"
$OutDir = Join-Path $RepoRoot "target\overwatch-desktop"
New-Item -ItemType Directory -Force $OutDir | Out-Null

Write-Host "==> Building Overwatch ARC CLI engine..."
& $OspreyBin $CliDir --compile --memory=arc -o (Join-Path $OutDir "overwatch.exe")
if ($LASTEXITCODE -ne 0) { throw "Overwatch CLI compile failed" }

Write-Host "==> Building Overwatch Osprey Native DLL (--target=windows-x64)..."
$AppDll = Join-Path $OutDir "app.dll"
& $OspreyBin build $UiDir --target=windows-x64 --memory=arc --no-warnings -o $AppDll
if ($LASTEXITCODE -ne 0) { throw "Overwatch UI DLL compile failed" }

if ($HostsRoot -and (Test-Path (Join-Path $HostsRoot "winui\OspreyHost\OspreyHost.csproj"))) {
    Write-Host "==> Publishing Windows WinUI 3 host with app.dll..."
    $WinUiProj = Join-Path $HostsRoot "winui\OspreyHost\OspreyHost.csproj"
    dotnet publish $WinUiProj -c Release -r win-x64 -o (Join-Path $OutDir "winui")
    if ($LASTEXITCODE -ne 0) { throw "WinUI 3 host publish failed" }
    New-Item -ItemType Directory -Force (Join-Path $OutDir "winui\app") | Out-Null
    Copy-Item $AppDll (Join-Path $OutDir "winui\app\app.dll") -Force
    Write-Host "==> Built Overwatch WinUI 3 desktop app -> $OutDir\winui"
} else {
    Write-Host "==> Built $AppDll. Set OSPREY_NATIVE_HOSTS to osprey-native\src\toolchain\hosts to package WinUI 3 host."
}
