param([switch]$Apply)

$ErrorActionPreference = 'Stop'
$workspace = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$artifactRoot = (Resolve-Path -LiteralPath (Join-Path $workspace 'artifacts')).Path.TrimEnd('\')
$prefix = $artifactRoot + '\'
$planPath = Join-Path $artifactRoot 'build-cleanup-plan-20261111.json'
$plan = Get-Content -LiteralPath $planPath -Raw | ConvertFrom-Json
if ($plan.Root -ne $artifactRoot) { throw 'Cleanup plan belongs to a different workspace.' }
$retained = @('ezee-3d-0.1.0-dev-20261111-glb-channels-repeat', 'ezee-3d-0.1.0-dev-20261111-glb-exr-snap')
$targets = @($plan.Directories) + @($plan.Archives)
$checked = foreach ($target in $targets) {
    if (-not (Test-Path -LiteralPath $target.Path)) { continue }
    $resolved = (Resolve-Path -LiteralPath $target.Path).Path
    if (-not $resolved.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Target leaves artifacts: $resolved"
    }
    if ((Split-Path -Parent $resolved) -ne $artifactRoot) { throw "Target is not an immediate artifact child: $resolved" }
    $name = Split-Path -Leaf $resolved
    if ($name -in $retained -or [IO.Path]::GetFileNameWithoutExtension($name) -in $retained) {
        throw "Retained build selected: $resolved"
    }
    $entry = Get-Item -LiteralPath $resolved -Force
    if (($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw "Reparse target: $resolved" }
    if ($target.Type -eq 'generated_directory') {
        if (-not $entry.PSIsContainer) { throw "Expected directory: $resolved" }
        $links = @(Get-ChildItem -LiteralPath $resolved -Recurse -Force -Attributes ReparsePoint)
        if ($links.Count) { throw "Directory contains reparse points: $resolved" }
        $files = @(Get-ChildItem -LiteralPath $resolved -File -Recurse -Force)
        if (-not ($files | Where-Object Name -eq 'ezee.exe') -or -not ($files | Where-Object Name -eq 'ezee-app.exe')) {
            throw "Directory is not an EZEE generated binary copy: $resolved"
        }
    } elseif ($target.Type -eq 'superseded_zip') {
        if ($entry.PSIsContainer -or $name -notlike 'ezee-3d-*.zip') { throw "Not a build ZIP: $resolved" }
    } else { throw "Unknown cleanup entry: $resolved" }
    $target
}
$estimate = ($checked | Measure-Object Bytes -Sum).Sum
Write-Host ("Selected {0} obsolete build copies; {1:N2} GiB logical. Retaining current + fallback." -f $checked.Count, ($estimate / 1GB))
if (-not $Apply) {
    Write-Host 'Preview only. Add -Apply to remove these generated copies.'
    $checked | Select-Object Type, Name, Bytes | Format-Table -AutoSize
    exit 0
}
$records = Join-Path $artifactRoot 'retained-build-records-20261111'
New-Item -ItemType Directory -Path $records -Force | Out-Null
$before = (Get-PSDrive -Name ([IO.Path]::GetPathRoot($artifactRoot).TrimEnd(':\'))).Free
$removed = [Collections.Generic.List[object]]::new()
foreach ($target in $checked) {
    if ($target.Type -eq 'generated_directory') {
        foreach ($record in Get-ChildItem -LiteralPath $target.Path -File -Recurse -Force |
            Where-Object Name -in @('BUILD_INFO.json', 'verification.json', 'supplemental-verification.json')) {
            $relative = $record.FullName.Substring($target.Path.Length + 1)
            $destination = Join-Path (Join-Path $records $target.Name) $relative
            New-Item -ItemType Directory -Path (Split-Path -Parent $destination) -Force | Out-Null
            Copy-Item -LiteralPath $record.FullName -Destination $destination
        }
        Remove-Item -LiteralPath $target.Path -Recurse -Force
    } else {
        $checksum = $target.Path + '.sha256'
        if (Test-Path -LiteralPath $checksum -PathType Leaf) {
            Copy-Item -LiteralPath $checksum -Destination (Join-Path $records ([IO.Path]::GetFileName($checksum)))
            Remove-Item -LiteralPath $checksum -Force
        }
        Remove-Item -LiteralPath $target.Path -Force
    }
    $removed.Add($target)
    if ($removed.Count % 50 -eq 0) { Write-Host "Removed $($removed.Count) copies" }
}
$after = (Get-PSDrive -Name ([IO.Path]::GetPathRoot($artifactRoot).TrimEnd(':\'))).Free
[ordered]@{ Removed=$removed.ToArray(); Retained=$retained; FreeBefore=$before; FreeAfter=$after; RecoveredBytes=$after-$before } |
    ConvertTo-Json -Depth 7 | Set-Content -LiteralPath (Join-Path $artifactRoot 'build-cleanup-result-20261111.json') -Encoding utf8
Write-Host ("Recovered {0:N2} GiB; free {1:N2} GiB." -f (($after-$before)/1GB), ($after/1GB))
