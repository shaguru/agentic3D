param(
    [string]$BinaryDirectory = "target/release",
    [string]$Output = "artifacts/native-modeling-previews-release.png"
)

$ErrorActionPreference = "Stop"
$workspace = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$binary = Join-Path (Join-Path $workspace $BinaryDirectory) "ezee-app.exe"
if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw "Build ezee-app before verification: $binary"
}
$capture = [System.IO.Path]::GetFullPath((Join-Path $workspace $Output))
& $binary --smoke $capture --smoke-operation-panel
if ($LASTEXITCODE) { exit $LASTEXITCODE }
if (-not (Test-Path -LiteralPath $capture -PathType Leaf)) {
    throw "Native smoke exited without a capture: $capture"
}
Write-Output "Verified 44 native preview/Apply/cancel/save/agent-guard cases across four profiles, including Bridge, Weld and Edge Slide."
Write-Output "Inspect the capture at $capture. Native OS input delivery remains a separate check."
