$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
$locator = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$msbuild = & $locator -latest -products '*' -requires Microsoft.Component.MSBuild -find 'MSBuild\Current\Bin\amd64\MSBuild.exe' | Select-Object -First 1
if (-not $msbuild) { throw 'Install Visual Studio MSBuild and Windows application development tools.' }
& $msbuild PolyApp.csproj /restore /m /p:Configuration=Release /p:Platform=x64
exit $LASTEXITCODE
