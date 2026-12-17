param([string]$Makensis, [string]$CrtDll)
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
Push-Location $project
try {
    if (-not $Makensis) {
        $command = Get-Command makensis -ErrorAction SilentlyContinue
        if ($command) { $Makensis = $command.Source }
        else { $Makensis = Join-Path $env:USERPROFILE 'AppData\Local\tauri\NSIS\makensis.exe' }
    }
    if (-not (Test-Path -LiteralPath $Makensis)) { throw 'Install NSIS or pass -Makensis with its full path.' }
    if (-not $CrtDll) {
        $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
        $vsRoots = & $vswhere -all -products '*' -property installationPath
        $CrtDll = $vsRoots | ForEach-Object { Get-ChildItem (Join-Path $_ 'VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT\vcruntime140.dll') -ErrorAction SilentlyContinue } |
            Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $CrtDll -or -not (Test-Path -LiteralPath $CrtDll)) { throw 'Pass -CrtDll from the Visual C++ x64 redistributable directory.' }
    $metadata = cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cargo metadata failed' }
    $package = $metadata.packages | Where-Object name -eq keybox
    $version = $package.version
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    $output = Join-Path $project "release\$version"
    New-Item -ItemType Directory -Path $output -Force | Out-Null
    $exe = Join-Path $metadata.target_directory 'release\keybox.exe'
    $installer = Join-Path $output "KeyBox_${version}_x64-setup.exe"
    & $Makensis '/V2' "/DVERSION=$version" "/DAPP_EXE=$exe" "/DCRT_DLL=$CrtDll" "/DOUTPUT_FILE=$installer" (Join-Path $project 'packaging\windows.nsi')
    if ($LASTEXITCODE -ne 0) { throw 'NSIS packaging failed' }
    Write-Output $installer
} finally { Pop-Location }
