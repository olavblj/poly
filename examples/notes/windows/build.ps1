# Run by `poly build PROJECT/poly.json windows OUT` from OUT. Builds the shared Rust host and the
# WinUI app (incremental: MSBuild keeps obj/ and bin/ in OUT/support/windows between builds) and
# puts the app in OUT/windows/app/Notes.exe with notes-host.exe beside it.
$ErrorActionPreference = 'Stop'
$root = (Get-Location).Path
$mode = if ($env:POLY_BUILD_MODE -eq 'release') { 'Release' } else { 'Debug' }
cargo build --release --manifest-path support/host/Cargo.toml
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$locator = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$msbuild = & $locator -latest -products '*' -requires Microsoft.Component.MSBuild -find 'MSBuild\Current\Bin\amd64\MSBuild.exe' | Select-Object -First 1
if (-not $msbuild) { throw 'Install Visual Studio MSBuild and Windows application development tools.' }
$out = Join-Path $root 'windows\app\'
& $msbuild support/windows/Notes.csproj /restore /m /nologo /v:minimal "/p:Configuration=$mode" /p:Platform=x64 "/p:OutDir=$out"
exit $LASTEXITCODE
