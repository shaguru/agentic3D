param(
    [string]$BinaryDirectory = "target/debug",
    [string]$PackageName = "ezee-3d-0.1.0-dev-windows-x64-surface-bounded-modifiers",
    [string]$PerformanceEvidence = "",
    [string]$PerformanceBaseline = ""
)

$ErrorActionPreference = "Stop"
$workspace = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if ($PackageName -notmatch '^ezee-3d-[a-zA-Z0-9.-]+$') {
    throw "PackageName must be a simple ezee-3d- prefixed name."
}
$binarySource = if ([System.IO.Path]::IsPathRooted($BinaryDirectory)) {
    $BinaryDirectory
} else {
    Join-Path $workspace $BinaryDirectory
}
$binaries = (Resolve-Path -LiteralPath $binarySource).Path
foreach ($name in @("ezee.exe", "ezee-app.exe")) {
    if (-not (Test-Path -LiteralPath (Join-Path $binaries $name) -PathType Leaf)) {
        throw "Build the workspace first: missing $name in $binaries"
    }
}
$performanceSource = $null
$performanceBaselineSource = $null
if ($PerformanceEvidence) {
    $performanceSource = (Resolve-Path -LiteralPath $PerformanceEvidence).Path
    $performanceRecord = Get-Content -LiteralPath $performanceSource -Raw | ConvertFrom-Json
    $cliHash = (Get-FileHash -LiteralPath (Join-Path $binaries "ezee.exe") -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($performanceRecord.benchmark -ne "ezee_alpha_performance" -or $performanceRecord.binary_sha256 -ne $cliHash) {
        throw "Performance evidence must identify the exact packaged CLI SHA-256."
    }
}
if ($PerformanceBaseline) {
    if (-not $performanceSource) {
        throw "PerformanceBaseline requires PerformanceEvidence."
    }
    $performanceBaselineSource = (Resolve-Path -LiteralPath $PerformanceBaseline).Path
    $baselineRecord = Get-Content -LiteralPath $performanceBaselineSource -Raw | ConvertFrom-Json
    if ($baselineRecord.benchmark -ne "ezee_alpha_performance" -or
        $baselineRecord.benchmark_version -ne 2 -or $performanceRecord.benchmark_version -ne 2 -or
        $baselineRecord.harness_sha256 -ne $performanceRecord.harness_sha256 -or
        $baselineRecord.contract_sha256 -ne $performanceRecord.contract_sha256) {
        throw "Performance baseline requires matching version-2 harness and output contracts."
    }
}
$artifacts = Join-Path $workspace "artifacts"
$package = Join-Path $artifacts $PackageName
$archive = "$package.zip"
if ((Test-Path -LiteralPath $package) -or (Test-Path -LiteralPath $archive)) {
    throw "Package already exists; choose a new PackageName."
}
New-Item -ItemType Directory -Path $package | Out-Null
foreach ($name in @("ezee.exe", "ezee-app.exe")) {
    Copy-Item -LiteralPath (Join-Path $binaries $name) -Destination $package
}
foreach ($name in @("README.md", "ROADMAP.md", "CHANGELOG.md", "LICENSE", "SECURITY.md", "CONTRIBUTING.md")) {
    Copy-Item -LiteralPath (Join-Path $workspace $name) -Destination $package
}
foreach ($name in @("assets", "docs", "examples", "python")) {
    $source = Join-Path $workspace $name
    foreach ($file in Get-ChildItem -LiteralPath $source -File -Recurse) {
        $relative = $file.FullName.Substring($workspace.Length + 1)
        if ($relative -match '(^|[\\/])(__pycache__|[^\\/]+\.egg-info)([\\/]|$)' -or
            $file.Extension -in @(".pyc", ".pyo", ".bak")) {
            continue
        }
        $destination = Join-Path $package $relative
        New-Item -ItemType Directory -Force -Path (Split-Path $destination) | Out-Null
        Copy-Item -LiteralPath $file.FullName -Destination $destination
    }
}
$packagedTools = Join-Path $package "tools"
New-Item -ItemType Directory -Path $packagedTools | Out-Null
Copy-Item -LiteralPath (Join-Path $workspace "tools/benchmark_alpha.py") -Destination $packagedTools
Copy-Item -LiteralPath (Join-Path $workspace "tools/benchmark_native.py") -Destination $packagedTools
Copy-Item -LiteralPath (Join-Path $workspace "tools/compare_alpha_performance.py") -Destination $packagedTools
Copy-Item -LiteralPath (Join-Path $workspace "tools/verify_native_os_input.py") -Destination $packagedTools
Copy-Item -LiteralPath (Join-Path $workspace "tools/verify_boolean_snapping.py") -Destination $packagedTools
Copy-Item -LiteralPath (Join-Path $workspace "tools/verify_live_boolean_bridge.py") -Destination $packagedTools
Copy-Item -LiteralPath (Join-Path $workspace "tools/audit_modifier_categories.py") -Destination $packagedTools
if ($performanceSource) {
    $evidenceDirectory = Join-Path $package "evidence"
    New-Item -ItemType Directory -Path $evidenceDirectory | Out-Null
    Copy-Item -LiteralPath $performanceSource -Destination (Join-Path $evidenceDirectory "alpha-performance.json")
    if ($performanceBaselineSource) {
        Copy-Item -LiteralPath $performanceBaselineSource -Destination (Join-Path $evidenceDirectory "alpha-performance-before.json")
    }
}
$samples = Join-Path $package "samples"
New-Item -ItemType Directory -Path $samples | Out-Null
foreach ($pair in @(
    @("rounded-bevel-model.ezee", "modeling.ezee"),
    @("boolean-boxes-model.ezee", "boolean-boxes.ezee"),
    @("boolean-boxes-model-source.ezee", "boolean-boxes-source.ezee"),
    @("boolean-boxes-model.png", "boolean-boxes.png"),
    @("boolean-boxes-model.command-log.json", "boolean-boxes.command-log.json"),
    @("boolean-modifier-model.ezee", "boolean-modifier.ezee"),
    @("boolean-modifier-model-source.glb", "boolean-modifier-source.glb"),
    @("boolean-modifier-model-base.ezee", "boolean-modifier-base.ezee"),
    @("boolean-modifier-model.command-log.json", "boolean-modifier.command-log.json"),
    @("boolean-modifier-model.png", "boolean-modifier.png"),
    @("boolean-modifier-model.boolean.json", "boolean-modifier.report.json"),
    @("weighted-normal-model.ezee", "weighted-normal.ezee"),
    @("animation-model.ezee", "animation.ezee"),
    @("keyframes-model.ezee", "keyframes.ezee"),
    @("native-shapes-release.ezee", "shapes.ezee"),
    @("component-transform-model.ezee", "component-transforms.ezee"),
    @("lighting-model.ezee", "lighting.ezee"),
    @("light-presets-model.ezee", "light-presets.ezee"),
    @("light-presets-model-source.ezee", "light-presets-source.ezee"),
    @("light-presets-model-studio.png", "light-presets-studio.png"),
    @("light-presets-model-three_point.png", "light-presets-three-point.png"),
    @("light-presets-model-product.png", "light-presets-product.png"),
    @("light-presets-model-overcast.png", "light-presets-overcast.png"),
    @("modeling-workflows-model-beveled-prop.ezee", "modeling-beveled-prop.ezee"),
    @("modeling-workflows-model-beveled-prop-source.ezee", "modeling-beveled-prop-source.ezee"),
    @("modeling-workflows-model-beveled-prop-base.ezee", "modeling-beveled-prop-base.ezee"),
    @("modeling-workflows-model-beveled-prop.png", "modeling-beveled-prop.png"),
    @("modeling-workflows-model-beveled-prop.command-log.json", "modeling-beveled-prop.command-log.json"),
    @("modeling-workflows-model-handle.ezee", "modeling-handle.ezee"),
    @("modeling-workflows-model-handle-source.ezee", "modeling-handle-source.ezee"),
    @("modeling-workflows-model-handle-base.ezee", "modeling-handle-base.ezee"),
    @("modeling-workflows-model-handle.png", "modeling-handle.png"),
    @("modeling-workflows-model-handle.command-log.json", "modeling-handle.command-log.json"),
    @("modeling-workflows-model-chair.ezee", "modeling-chair.ezee"),
    @("modeling-workflows-model-chair-source.ezee", "modeling-chair-source.ezee"),
    @("modeling-workflows-model-chair-base.ezee", "modeling-chair-base.ezee"),
    @("modeling-workflows-model-chair.png", "modeling-chair.png"),
    @("modeling-workflows-model-chair.command-log.json", "modeling-chair.command-log.json"),
    @("bevel-after-recess-model.ezee", "bevel-after-recess.ezee"),
    @("bevel-after-recess-model-source.ezee", "bevel-after-recess-source.ezee"),
    @("bevel-after-recess-model-base.ezee", "bevel-after-recess-base.ezee"),
    @("bevel-after-recess-model.command-log.json", "bevel-after-recess.command-log.json"),
    @("bevel-after-recess-model.png", "bevel-after-recess.png"),
    @("agent-snapshot-review.ezee", "agent-snapshot-review.ezee"),
    @("agent-snapshot-review.snapshot.json", "agent-snapshot-review.snapshot.json"),
    @("agent-snapshot-review.png", "agent-snapshot-review.png"),
    @("agent-snapshot-review.svg", "agent-snapshot-review.svg"),
    @("bridge-model.ezee", "bridge.ezee"),
    @("bridge-model-source.ezee", "bridge-source.ezee"),
    @("topology-model.ezee", "topology.ezee"),
    @("topology-model-source.ezee", "topology-source.ezee"),
    @("connect-model.ezee", "connect.ezee"),
    @("connect-model-source.ezee", "connect-source.ezee"),
    @("connect-model-base.ezee", "connect-base.ezee"),
    @("connect-model.command-log.json", "connect.command-log.json"),
    @("connect-model.png", "connect.png"),
    @("interior-connect-model.ezee", "interior-connect.ezee"),
    @("interior-connect-model-source.ezee", "interior-connect-source.ezee"),
    @("interior-connect-model-base.ezee", "interior-connect-base.ezee"),
    @("interior-connect-model.command-log.json", "interior-connect.command-log.json"),
    @("interior-connect-model.png", "interior-connect.png"),
    @("loop-cuts-model.ezee", "loop-cuts.ezee"),
    @("loop-cuts-model-source.ezee", "loop-cuts-source.ezee"),
    @("loop-editing-model.ezee", "loop-editing.ezee"),
    @("loop-editing-model-source.ezee", "loop-editing-source.ezee"),
    @("bevel-options-model.ezee", "bevel-options.ezee"),
    @("bevel-options-model-source.ezee", "bevel-options-source.ezee"),
    @("bevel-profile-model.ezee", "bevel-profile.ezee"),
    @("bevel-profile-model-source.ezee", "bevel-profile-source.ezee"),
    @("bevel-boundary-model.ezee", "bevel-boundary.ezee"),
    @("bevel-boundary-model-source.ezee", "bevel-boundary-source.ezee"),
    @("object-combine-model.ezee", "object-combine.ezee"),
    @("object-combine-model-source.ezee", "object-combine-source.ezee"),
    @("transform-freeze-model.ezee", "transform-freeze.ezee"),
    @("transform-freeze-model-source.ezee", "transform-freeze-source.ezee"),
    @("property-keying-model.ezee", "property-keying.ezee"),
    @("property-keying-model-source.ezee", "property-keying-source.ezee"),
    @("property-keying-model-frame-000.png", "property-keying-frame-000.png"),
    @("property-keying-model-frame-024.png", "property-keying-frame-024.png"),
    @("simple-deform-model.ezee", "simple-deform.ezee"),
    @("simple-deform-model-source.ezee", "simple-deform-source.ezee"),
    @("simple-deform-model-frame-000.png", "simple-deform-frame-000.png"),
    @("simple-deform-model-frame-024.png", "simple-deform-frame-024.png"),
    @("bounded-deform-model.ezee", "bounded-deform.ezee"),
    @("bounded-deform-model-base.ezee", "bounded-deform-base.ezee"),
    @("bounded-deform-model.command-log.json", "bounded-deform.command-log.json"),
    @("bounded-deform-model.png", "bounded-deform.png"),
    @("bounded-deform-model.bounded-deform.json", "bounded-deform.report.json"),
    @("modifier-catalog-model.ezee", "modifier-catalog.ezee"),
    @("modifier-catalog-model.png", "modifier-catalog.png"),
    @("modifier-catalog-model.modifier-catalog.json", "modifier-catalog.report.json"),
    @("uv-transform-model.ezee", "uv-transform.ezee"),
    @("uv-transform-model-source.ezee", "uv-transform-source.ezee"),
    @("uv-transform-model-frame-000.png", "uv-transform-frame-000.png"),
    @("uv-transform-model-frame-001.png", "uv-transform-frame-001.png"),
    @("textures/checker.png", "textures/checker.png"),
    @("texture-alpha-model.ezee", "texture-alpha.ezee"),
    @("texture-alpha-model.png", "texture-alpha.png"),
    @("textures/alpha-windows.png", "textures/alpha-windows.png"),
    @("uv-island-pack-model.ezee", "uv-island-pack.ezee"),
    @("uv-island-pack-model-source.ezee", "uv-island-pack-source.ezee"),
    @("uv-island-pack-model-base.ezee", "uv-island-pack-base.ezee"),
    @("uv-island-pack-model.command-log.json", "uv-island-pack.command-log.json"),
    @("uv-island-pack-model.png", "uv-island-pack.png"),
    @("textures/island-pack-checker.png", "textures/island-pack-checker.png"),
    @("native-face-orientation-20261111.ezee", "face-orientation.ezee"),
    @("native-face-orientation-20261111.png", "face-orientation.png"),
    @("quadrangulate-model.ezee", "quadrangulate.ezee"),
    @("quadrangulate-model-source.ezee", "quadrangulate-source.ezee"),
    @("quadrangulate-model-base.ezee", "quadrangulate-base.ezee"),
    @("quadrangulate-model.command-log.json", "quadrangulate.command-log.json"),
    @("quadrangulate-model.png", "quadrangulate.png"),
    @("native-normals-release-20261111.ezee", "normal-diagnostics.ezee"),
    @("native-normals-release-20261111.png", "normal-diagnostics.png"),
    @("native-multi-key-release-20261111.ezee", "multi-key-retime.ezee"),
    @("native-multi-key-release-20261111.png", "multi-key-retime.png"),
    @("knife-model.ezee", "knife.ezee"),
    @("knife-model-source.ezee", "knife-source.ezee"),
    @("knife-model-base.ezee", "knife-base.ezee"),
    @("knife-model.command-log.json", "knife.command-log.json"),
    @("knife-model.png", "knife.png"),
    @("depth-of-field-model.ezee", "depth-of-field.ezee"),
    @("depth-of-field-model.png", "depth-of-field.png"),
    @("depth-of-field-model-pinhole.png", "depth-of-field-pinhole.png"),
    @("native-key-scale-release-20261111.ezee", "key-time-scale.ezee"),
    @("native-key-scale-release-20261111.png", "key-time-scale.png"),
    @("conformal-uv-model.ezee", "conformal-uv.ezee"),
    @("conformal-uv-model-source.ezee", "conformal-uv-source.ezee"),
    @("conformal-uv-model-base.ezee", "conformal-uv-base.ezee"),
    @("conformal-uv-model.command-log.json", "conformal-uv.command-log.json"),
    @("conformal-uv-model.png", "conformal-uv.png"),
    @("conformal-uv-model.uv.svg", "conformal-uv.uv.svg"),
    @("textures/conformal-checker.png", "textures/conformal-checker.png"),
    @("native-timeline-drag-release-20261111.ezee", "timeline-drag.ezee"),
    @("native-timeline-drag-release-20261111.png", "timeline-drag.png"),
    @("native-render-jobs-release-20261111.ezee", "background-render.ezee"),
    @("native-render-jobs-release-20261111.png", "background-render.png"),
    @("native-render-jobs-release-20261111.native-render-jobs.json", "background-render.native-render-jobs.json"),
    @("knife-intersections-model.ezee", "knife-intersections.ezee"),
    @("knife-intersections-model-source.ezee", "knife-intersections-source.ezee"),
    @("knife-intersections-model-base.ezee", "knife-intersections-base.ezee"),
    @("knife-intersections-model.command-log.json", "knife-intersections.command-log.json"),
    @("knife-intersections-model.png", "knife-intersections.png"),
    @("obj-conversion-model.ezee", "obj-conversion.ezee"),
    @("obj-conversion-model.obj", "obj-conversion.obj"),
    @("obj-conversion-model-base.ezee", "obj-conversion-base.ezee"),
    @("obj-conversion-model.command-log.json", "obj-conversion.command-log.json"),
    @("obj-conversion-model.png", "obj-conversion.png"),
    @("native-planar-handles-release-20261111.ezee", "planar-handles.ezee"),
    @("native-planar-handles-release-20261111.png", "planar-handles.png"),
    @("native-obj-options-release-20261111.obj-import-options.json", "obj-conversion.native-report.json"),
    @("glb-import-model.ezee", "glb-import.ezee"),
    @("glb-import-model.glb", "glb-import.glb"),
    @("glb-import-model-base.ezee", "glb-import-base.ezee"),
    @("glb-import-model.command-log.json", "glb-import.command-log.json"),
    @("glb-import-model.png", "glb-import.png"),
    @("glb-import-model.glb-import.json", "glb-import.report.json"),
    @("transform-channels-model.ezee", "transform-channels.ezee"),
    @("transform-channels-model-source.ezee", "transform-channels-source.ezee"),
    @("transform-channels-model-base.ezee", "transform-channels-base.ezee"),
    @("transform-channels-model.command-log.json", "transform-channels.command-log.json"),
    @("transform-channels-model.png", "transform-channels.png"),
    @("transform-channels-model-report.json", "transform-channels.report.json"),
    @("native-repeat-last-release-20261111.ezee", "repeat-last.ezee"),
    @("native-repeat-last-release-20261111.png", "repeat-last.png"),
    @("native-transform-channels-release-20261111.transform-channels.json", "transform-channels.native-report.json"),
    @("glb-exr-export-model.ezee", "glb-exr-export.ezee"),
    @("glb-exr-export-model.glb", "glb-exr-export.glb"),
    @("glb-exr-export-model.exr", "glb-exr-export.exr"),
    @("glb-exr-export-model.png", "glb-exr-export.png"),
    @("glb-exr-export-model-base.ezee", "glb-exr-export-base.ezee"),
    @("glb-exr-export-model.command-log.json", "glb-exr-export.command-log.json"),
    @("glb-exr-export-model.export.json", "glb-exr-export.report.json"),
    @("glb-exr-export-model-exr-frames/frame_000000.exr", "glb-exr-export-frames/frame_000000.exr"),
    @("glb-exr-export-model-exr-frames/frame_000001.exr", "glb-exr-export-frames/frame_000001.exr"),
    @("vertex-snapping-model.ezee", "vertex-snapping.ezee"),
    @("vertex-snapping-model.png", "vertex-snapping.png"),
    @("edge-snapping-model.ezee", "edge-snapping.ezee"),
    @("edge-snapping-model.png", "edge-snapping.png"),
    @("edge-snapping-model.edge-snapping.json", "edge-snapping.report.json"),
    @("surface-snapping-model.ezee", "surface-snapping.ezee"),
    @("surface-snapping-model.png", "surface-snapping.png"),
    @("surface-snapping-model.surface-snap.json", "surface-snapping.report.json"),
    @("morph-import-model.ezee", "morph-import.ezee"),
    @("morph-import-model-base.ezee", "morph-import-base.ezee"),
    @("morph-import-model.command-log.json", "morph-import.command-log.json"),
    @("morph-import-model-source.glb", "morph-import-source.glb"),
    @("morph-import-model.glb", "morph-import.glb"),
    @("morph-import-model.morph-import.json", "morph-import.report.json"),
    @("dissolve-model.ezee", "dissolve.ezee"),
    @("dissolve-model-source.ezee", "dissolve-source.ezee"),
    @("primitives-model.ezee", "primitives.ezee"),
    @("texture-import-managed.ezee", "texture-import.ezee"),
    @("extrude-inset-model.ezee", "extrude-inset.ezee"),
    @("extrude-inset-model-source.ezee", "extrude-inset-source.ezee"),
    @("gltf-morph-model.ezee", "gltf-morph.ezee"),
    @("gltf-morph-model.gltf", "gltf-morph.gltf")
)) {
    $source = Join-Path $artifacts $pair[0]
    if (Test-Path -LiteralPath $source) {
        $sampleDestination = Join-Path $samples $pair[1]
        New-Item -ItemType Directory -Force -Path (Split-Path $sampleDestination) | Out-Null
        Copy-Item -LiteralPath $source -Destination $sampleDestination
    }
}
$utf8 = [System.Text.UTF8Encoding]::new($false)
function Write-PackageText([string]$Name, [string]$Content) {
    [System.IO.File]::WriteAllText((Join-Path $package $Name), ($Content -replace "`r?`n", "`r`n"), $utf8)
}
Write-PackageText "START_EZEE.cmd" @'
@echo off
pushd "%~dp0"
"%~dp0ezee-app.exe" %*
set "EZEE_EXIT=%ERRORLEVEL%"
popd
exit /b %EZEE_EXIT%
'@
Write-PackageText "START_EZEE.ps1" @'
Push-Location -LiteralPath $PSScriptRoot
try {
    & "$PSScriptRoot\ezee-app.exe" @args
    $ezeeExit = $LASTEXITCODE
} finally {
    Pop-Location
}
exit $ezeeExit
'@
Write-PackageText "START_GETTING_STARTED.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --guide %*
'@
Write-PackageText "START_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\modeling.ezee"
'@
Write-PackageText "START_BOOLEAN_BOXES_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\boolean-boxes.ezee"
'@
Write-PackageText "START_BOOLEAN_BOXES_SOURCE.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\boolean-boxes-source.ezee"
'@
Write-PackageText "START_BOOLEAN_MODIFIER_DEMO.cmd" @'
@echo off
echo Select the Boolean target and edit its live Boolean modifier in Properties.
echo Unhide the operand and move it to change the cut. Both source objects stay editable.
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\boolean-modifier.ezee" %*
'@
Write-PackageText "START_COMPONENT_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\component-transforms.ezee"
'@
Write-PackageText "START_ANIMATION_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\keyframes.ezee"
'@
Write-PackageText "START_SHAPE_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\shapes.ezee"
'@
Write-PackageText "START_LIGHTING_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\lighting.ezee"
'@
Write-PackageText "START_LIGHT_PRESETS_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\light-presets.ezee"
'@
Write-PackageText "START_MODELING_WORKFLOWS_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\modeling-beveled-prop.ezee"
'@
Write-PackageText "START_MODELING_HANDLE_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\modeling-handle.ezee"
'@
Write-PackageText "START_MODELING_CHAIR_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\modeling-chair.ezee"
'@
Write-PackageText "START_BEVEL_AFTER_RECESS_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\bevel-after-recess.ezee"
'@
Write-PackageText "START_AGENT_SNAPSHOT_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\agent-snapshot-review.ezee"
'@
Write-PackageText "START_BRIDGE_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\bridge-source.ezee"
'@
Write-PackageText "START_TOPOLOGY_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\topology-source.ezee"
'@
Write-PackageText "START_CONNECT_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\connect-source.ezee"
'@
Write-PackageText "START_INTERIOR_CONNECT_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\interior-connect-source.ezee"
'@
Write-PackageText "START_LOOP_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\loop-cuts-source.ezee"
'@
Write-PackageText "START_LOOP_EDITING_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\loop-editing.ezee"
'@
Write-PackageText "START_BEVEL_OPTIONS_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\bevel-options.ezee"
'@
Write-PackageText "START_BEVEL_PROFILE_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\bevel-profile.ezee"
'@
Write-PackageText "START_DISSOLVE_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\dissolve-source.ezee"
'@
Write-PackageText "START_BEVEL_BOUNDARY_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\bevel-boundary-source.ezee"
'@
Write-PackageText "START_PRIMITIVES_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\primitives.ezee"
'@
Write-PackageText "START_OBJECT_COMBINE_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\object-combine-source.ezee"
'@
Write-PackageText "START_TEXTURE_IMPORT_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\texture-import.ezee"
'@
Write-PackageText "START_TEXTURE_ALPHA_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\texture-alpha.ezee"
'@
Write-PackageText "START_TRANSFORM_FREEZE_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\transform-freeze-source.ezee"
'@
Write-PackageText "START_UV_ISLAND_PACK_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\uv-island-pack-source.ezee"
'@
Write-PackageText "START_FACE_ORIENTATION_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\face-orientation.ezee"
'@
Write-PackageText "START_QUADRANGULATE_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\quadrangulate-source.ezee"
'@
Write-PackageText "START_NORMAL_DIAGNOSTICS_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\normal-diagnostics.ezee"
'@
Write-PackageText "START_MULTI_KEY_RETIME_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\multi-key-retime.ezee"
'@
Write-PackageText "START_KNIFE_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\knife-source.ezee"
'@
Write-PackageText "START_DEPTH_OF_FIELD_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\depth-of-field.ezee"
'@
Write-PackageText "START_KEY_TIME_SCALE_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\key-time-scale.ezee"
'@
Write-PackageText "START_CONFORMAL_UV_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\conformal-uv-source.ezee"
'@
Write-PackageText "START_TIMELINE_DRAG_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\timeline-drag.ezee"
'@
Write-PackageText "START_BACKGROUND_RENDER_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\background-render.ezee"
'@
Write-PackageText "START_KNIFE_INTERSECTIONS_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\knife-intersections-source.ezee"
'@
Write-PackageText "START_PLANAR_HANDLES_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\planar-handles.ezee"
'@
Write-PackageText "START_OBJ_CONVERSION_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\obj-conversion.ezee"
'@
Write-PackageText "START_GLB_IMPORT_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\glb-import.ezee"
'@
Write-PackageText "START_TRANSFORM_CHANNELS_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\transform-channels.ezee"
'@
Write-PackageText "START_REPEAT_LAST_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\repeat-last.ezee"
'@
Write-PackageText "START_GLB_EXR_EXPORT_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\glb-exr-export.ezee" %*
'@
Write-PackageText "START_VERTEX_SNAPPING_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\vertex-snapping.ezee" %*
'@
Write-PackageText "START_EDGE_SNAPPING_DEMO.cmd" @'
@echo off
echo Enable Edge snap and turn Vertex snap off. Choose Move and drag the blue X handle.
echo Aim its moving pivot at the orange plane's left edge midpoint at (3, 0, 0).
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\edge-snapping.ezee" %*
'@
Write-PackageText "START_SURFACE_SNAPPING_DEMO.cmd" @'
@echo off
echo Enable Surface snap and turn Vertex snap and Edge snap off. Choose Move.
echo Drag an axis or plane handle so its moving pivot approaches a visible face interior.
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\surface-snapping.ezee" %*
'@
Write-PackageText "START_GRID_SNAPPING_DEMO.cmd" @'
@echo off
echo Enable Grid snap in the toolbar. In Snap settings, set World grid step to 0.5 m.
echo Turn Vertex snap, Edge snap and Surface snap off, then drag a Move axis or plane handle.
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\vertex-snapping.ezee" %*
'@
Write-PackageText "START_MORPH_IMPORT_DEMO.cmd" @'
@echo off
echo Open Shape targets for Lift and Lean, then scrub the timeline from 0 to 24.
echo Weights add together and may be negative or greater than 1.
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\morph-import.ezee" %*
'@
Write-PackageText "START_PROPERTY_ANIMATION_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\property-keying.ezee"
'@
Write-PackageText "START_SIMPLE_DEFORM_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\simple-deform.ezee"
'@
Write-PackageText "START_BOUNDED_DEFORM_DEMO.cmd" @'
@echo off
echo Scrub frames 0 to 24 to compare bounded Bend, Twist and Taper.
echo In Simple Deform, edit Limit deformation, Lower, Upper and Falloff, then Update settings.
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\bounded-deform.ezee" %*
'@
Write-PackageText "START_MODIFIER_CATALOG_DEMO.cmd" @'
@echo off
echo In Object mode, open Properties - Add Modifier and browse the category groups.
echo Search Chamfer, Shell, TurboSmooth, Bend or CSG to find familiar aliases.
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\modifier-catalog.ezee" %*
'@
Write-PackageText "START_UV_TRANSFORM_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\uv-transform.ezee"
'@
Write-PackageText "START_EZEE_AGENT.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --agent-bridge "%~dp0agent-bridge.json" %*
'@
Write-PackageText "START_EXTRUDE_INSET_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\extrude-inset-source.ezee"
'@
Write-PackageText "START_GLTF_MORPH_DEMO.cmd" @'
@echo off
call "%~dp0START_EZEE.cmd" --project "%~dp0samples\gltf-morph.ezee"
'@
$registry = & (Join-Path $package "ezee.exe") registry --json | ConvertFrom-Json
if ($LASTEXITCODE) {
    throw "The packaged CLI could not enumerate the public registry."
}
$compatibility = & (Join-Path $package "ezee.exe") compatibility --json | ConvertFrom-Json
if ($LASTEXITCODE) {
    throw "The packaged CLI could not read its compatibility contract."
}
Write-PackageText "TEST_THIS_BUILD.md" @'
# Test this development build

Extract the entire ZIP into a writable folder. Run START_EZEE.cmd for a new
cube, or START_DEMO.cmd for the included modeling sample. No Rust installation
is needed. This Windows x64 development build requires a wgpu-capable GPU.

The ZIP's SHA-256 is recorded in the adjacent `<package>.zip.sha256` file.
Verify that external checksum before extracting. `BUILD_INFO.json` inside
this folder records the packaged binary sizes and SHA-256 hashes. The ZIP's
own checksum is kept outside the ZIP so it does not refer to itself.

Run START_GETTING_STARTED.cmd to open the in-app workflow and shortcut guide.
It is also available from Help in the toolbar or Getting started and shortcuts
in the Keymap menu.
For familiar terminology and the actual shipped shortcuts, read
docs/MAX_TO_EZEE.md, docs/BLENDER_TO_EZEE.md, or docs/MAYA_TO_EZEE.md.
docs/ALPHA_READINESS.md lists the supported-public-alpha gates still open.
docs/SUPPORT_POLICY.md records tested configurations, compatibility, manual
updates/rollback, and what to include in a problem report. docs/ACCESSIBILITY.md
and docs/PERFORMANCE.md describe the current verification boundary.

## A quick modeling test

This milestone adds source-surface Move snapping, axial limits and falloff for
Bend/Twist/Taper, and a grouped, searchable Add Modifier picker.
START_SURFACE_SNAPPING_DEMO.cmd opens the face-interior practice scene;
START_BOUNDED_DEFORM_DEMO.cmd opens three animated deformers;
START_MODIFIER_CATALOG_DEMO.cmd opens the modifier discovery fixture.
Live Boolean, vertex/edge/grid snapping, GLB and EXR demos remain included. The
instructions below describe what to exercise; this document does not certify
extraction or human acceptance. BUILD_INFO.json identifies the actual files.

The preceding slice adds GLB import, selective transform Freeze/Reset and Repeat Last.
START_GLB_IMPORT_DEMO.cmd opens the portable textured GLB scene; its original
samples/glb-import.glb can also be imported through Import. Use
START_TRANSFORM_CHANNELS_DEMO.cmd to compare selective Freeze and Reset.
START_REPEAT_LAST_DEMO.cmd opens a modeling fixture: select a face, apply an
Extrude or Inset, then press Shift+R to repeat on the current cap. Repeat values
are kept in the current editor session and are seeded by a successful Apply or
Save of a modeling preview. See docs/REPEAT_LAST_OPERATION.md.

1. On first launch choose 3ds Max, Blender, Maya, or EZEE in the Keymap chooser.
   You can change the profile later from the Keymap selector at the top right.
2. Orbit/pan/zoom using that preset. Frame selected with Z in Max or F in
   Blender/Maya. Home frames all objects.
3. Choose Face mode (Max: 4, Blender: Tab then 3, Maya: F11), select a cube
   face, and use Inset... or Extrude.... With Preview in viewport enabled,
   change a value and inspect the candidate. Try Cancel / Close or Escape,
   then repeat and Apply. Apply commits one undo step and closes the panel.
4. Switch to Object mode and open Add Modifier in Properties. Browse Geometry,
   Deformation, Transform, Normals / Surface, or Boolean, or search a familiar
   name such as Chamfer (Bevel) or Shell (Solidify). Add and adjust a modifier.
5. Undo/redo, save to a new .ezee path, then reopen your saved scene.
   Saving with a modeling preview enabled includes it atomically. Turn Preview
   off to edit parameters without including them in Save. During a preview,
   source picking/gizmos pause while camera navigation remains available.
6. Try a PBR material and Render PNG. The render preview shows the CPU result.
7. In Face mode, open PBR MATERIAL > Face material slots, add a second
   material, select a face, and use Assign selected faces. Clear the assignment
   and remove the slot to verify fallback material and undo/redo.
8. Run START_ANIMATION_DEMO.cmd (samples/keyframes.ezee), scrub the timeline,
   and try transform keys. The scene contains transform and shape-weight tracks.
   The KEYFRAME EDITOR below the timeline filters by object/property. Click a
   marker or use Select exact key… to retime a transform or shape-weight key,
   switch Linear/Step, edit values, Apply key, Delete key, then Undo/Redo.
   Occupied destination frames are rejected atomically; Save includes a pending
   key edit. Keys outside the playback range remain available in the exact list.
9. Open samples/component-transforms.ezee (or START_COMPONENT_DEMO.cmd).
   Select components in Vertex, Edge, or Face mode, then use Component Transform
   in Properties. Try World/Local axes, a custom pivot, Apply, undo, and redo.
10. In Vertex, Edge, or Face mode, enter a name under **SELECTION SETS** and
   click Save. Clear or change the selection, click Apply on the named set, and
   save/reopen the project. A topology edit that retires a stored source ID
   removes the set atomically; undo restores it.
11. Open Mesh diagnostics from Properties/F3. Try Source cage, Viewport, and
   Render targets on the demo, then use `ezee diagnose-mesh
   examples/mesh-fixtures/non-manifold-edge.json --json` to preflight invalid
   raw geometry without opening it as a project.
12. Click **Import...**, enter `examples/obj/cube.obj`, and choose **Import into
   scene**. The importer reports the OBJ unit/up-axis assumption and MTL
   fallbacks. Undo and redo the whole import. The CLI equivalent is
   `ezee.exe import-obj examples/obj/cube.obj imported.ezee`.
13. Run START_LIGHTING_DEMO.cmd for a three-light material scene. In Render,
    set Blue fill intensity to 0, then Apply render settings. Restore it to 100,
    then Apply again. The viewport now uses all three saved lights. Undo/redo
    the change and try Render PNG. Supported GPUs now show hard point-light
    shadows in the viewport. Camera orbit/pan reuses cached evaluated geometry
    and GPU buffers; edits, animation, materials, selection, and previews
    invalidate the affected object. Environment lighting and reflected paths
    still differ from the CPU output. Unsupported GPUs display a shadow fallback label.
14. For agent rendering, use the bundled Python SDK's `render_start()` and
    `wait_render()` helpers (or MCP `ezee_render_start` and `ezee_render_job`).
    The returned UUID exposes progress, final metadata, and cancellation through
    `cancel_render()` / `ezee_render_cancel`.
    For a fast geometry review, run START_AGENT_SNAPSHOT_DEMO.cmd and compare
    `samples/agent-snapshot-review.svg` with the shaded scene. The SVG shows
    all edges, including hidden edges. Python `summary()` and `snapshot()`
    (MCP `ezee_summary` and `ezee_snapshot`) return bounded world-space geometry
    and accurate scene bounds without rendering. See docs/AGENT_SNAPSHOTS.md.
15. To test push progress from a long-lived headless connection, call
    `app.render_subscribe()`, start a render, and drain `app.poll_events()`.
    Each event has method `render.job.progress` and a full status payload.
    `app.render_unsubscribe()` disables the stream. The same calls work through
    the live native bridge; only subscribed bridge clients receive events.
16. Run START_SHAPE_DEMO.cmd. In Object mode under SHAPE KEYS, select
    Taper and lift, then Edit target. Select a face, edge, or vertex and try
    Move/Rotate/Scale or numeric offsets. Apply or Save commits only that
    target. Reset discards offsets; Escape exits and discards pending offsets.
    Finish target editing returns to the animated modifier result. Scrub frames
    0, 12, and 24 to see the shape weight return to zero. The basis and second
    target stay unchanged. Try Undo/Redo and save/reopen a copy.
17. Run START_BRIDGE_DEMO.cmd. The two cap polygons have their eight boundary
    edges selected. Switch to Edge mode, open Bridge edge loops... from
    Properties or F3, and try Spans 4, Twist 0, and Taper 0.7. Cancel the
    preview, repeat and Apply, then undo/redo. Open samples/bridge.ezee for
    the saved result. In Vertex mode, Weld by distance... uses the same
    preview, Apply, Cancel, and undo path. See docs/MODELING_BRIDGE.md.
18. In Vertex, Edge, or Face mode choose Select or Box select, then drag a
    rectangle. Shift adds, Ctrl subtracts, and Escape cancels. Turn Select
    through on to include occluded components. Try All, None, Invert, Grow,
    Shrink, and Linked; in Edge mode also try Boundary, Loop, and Ring. An edge
    needs both endpoints inside the box and a face needs all its corners.
    Undo/redo the result. Box selection currently operates on the active
    object's components; object-mode boxes remain planned. See
    docs/MODELING_SELECTION.md.
19. Run START_TOPOLOGY_DEMO.cmd. In Edge mode the open top's boundary edges
    are selected. Use Fill holes... or Ctrl+Shift+F, try the triangulation
    option, Cancel, then repeat and Apply. In Face mode try Triangulate faces...
    or Ctrl+T. Undo/redo, Save, and reopen a copy. The repaired example in
    samples/topology.ezee has a contrasting cap material. See
    docs/MODELING_TOPOLOGY.md for ambiguous-boundary and attribute rules.
20. In Vertex, Edge, or Face mode, choose Lasso select or press Shift+B.
    Drag around components and release to close the polygon. Try Shift-add,
    Ctrl-subtract, Select through, Escape, Undo and Redo. Edges and face
    boundaries must fit completely inside the polygon. A self-crossing or
    degenerate polygon reports a message and leaves the selection unchanged.
21. Run START_LOOP_DEMO.cmd. Switch to Edge mode and clear the selected
    edges, then press Ctrl+R. Hover a visible source edge, click to choose the
    seed, move along the edge to slide, and click again or press Enter to apply.
    Escape or right-click cancels. With one edge already selected, Ctrl+R keeps
    the numeric operation panel; Place in viewport starts the hover tool.
    Set Cuts to 4 and adjust Slide to move the evenly spaced group. Enable
    Distance offset and try 0.1 local meters; excessive offsets reject the whole
    preview. Apply, keep the new loops selected, then choose Slide selected edges...
    from Properties or F3. Try Factor 0.3 and -0.3, Cancel, Apply, Undo/Redo,
    Save/reopen a copy. Source IDs and UVs stay attached. See
    docs/MODELING_LOOP_CUT.md and docs/MODELING_EDGE_SLIDE.md.
22. Click + Create (or F3 > Create primitive), choose Plane, Cylinder, or UV
    sphere, edit dimensions/segments and click Create. Move the object, Undo,
    Redo, Save and reopen it. Each creation is one undo step. The form creates
    at the origin and selects the new object. START_PRIMITIVES_DEMO.cmd opens
    a shaded plane/cylinder/sphere example.
23. Run START_TEXTURE_IMPORT_DEMO.cmd. This project contains imported glTF
    base-color images inside the .ezee file. Save As into a different directory,
    reopen, inspect Assets, and render; no source image files are required.
24. Enable Snap and open Snap settings in the toolbar. Try Move 0.1 m,
    Rotate 5 degrees, and Scale 10%, then drag viewport handles in Object and
    component modes. Try Local and World axes, Escape, Undo and Redo. Values
    snap relative to each drag's start; numeric fields remain exact. Snap
    settings persist on this device. For Vertex snap, see step 59; Grid snap is
    described in step 60, and Edge snap in step 63. Surface snapping remains planned.
25. Run START_EXTRUDE_INSET_DEMO.cmd. In Face mode open Inset..., turn
    Individual faces off, enable Percentage, and try 20%. Apply, then open
    Extrude... and choose Local direction [0,0,1]. On a cube, select adjacent
    faces and try Individual faces extrusion. Test Cancel/Undo/Redo and Save.
    samples/extrude-inset.ezee contains a finished result. Region inset needs
    coplanar faces forming a convex outside boundary without holes.
26. Run START_GLTF_MORPH_DEMO.cmd, scrub frames 0, 18, 24, and 48, and inspect
    the two shape weights and object motion. samples/gltf-morph.gltf preserves
    both targets plus weight/transform animation for another glTF viewer.
    Legacy NORMAL morph export remains outside the POSITION-only import subset.
    For editable additive import, see step 61 and docs/GLTF_MORPH_IMPORT.md.
27. Run START_LOOP_EDITING_DEMO.cmd for four selected loops created with a
    0.12 m offset and then slid together. In Edge mode choose Slide selected
    edges from F3 or Properties. Try Factor -0.3, Cancel, repeat and Apply,
    then Undo/Redo and Save. samples/loop-editing-source.ezee contains the
    original seed selection for testing Distance offset with Ctrl+R.
28. Run START_BEVEL_OPTIONS_DEMO.cmd to compare Patch, Sharp, and a clamped
    wide edge bevel. Open samples/bevel-options-source.ezee to start from the
    selected corner edges, then open Bevel. Try Miter Auto/Patch/Sharp and
    Clamp overlap with a width too large for the source. Inspect the reported
    effective width, Cancel, Apply, Undo/Redo, and Save/reopen a copy.
    The Bevel modifier inspector offers the same edge options. Vertex chamfer
    keeps Auto miter and strict width. See docs/MODELING_BEVEL.md.
29. Run START_BEVEL_PROFILE_DEMO.cmd to compare editable round and asymmetric
    profile modifiers plus a clamped custom source edit. Select either of the
    first two objects and edit its Bevel profile graph or normalized point rows
    in Properties, then try Reset, Update settings, Undo/Redo, and Save/reopen.
    samples/bevel-profile-source.ezee contains the original selected-edge cage
    for trying the curve controls in the Bevel operation panel. Invalid curves
    keep the committed scene unchanged and remain editable for correction.
30. Run START_DISSOLVE_DEMO.cmd. In Edge mode choose Dissolve from F3 or
    Properties to preview removing the selected interior division. Try Cancel,
    repeat and Apply, then Undo/Redo. Vertex mode uses the same action for
    selected vertices. Test Save/reopen a copy; samples/dissolve.ezee contains
    the simplified result. Dissolve retains the surrounding planar surface;
    incompatible seams, materials, holes, or nonplanar regions reject with an
    explanation. See docs/MODELING_DISSOLVE.md.
31. Run START_BEVEL_BOUNDARY_DEMO.cmd. In Vertex mode open Bevel and choose
    Boundary corners to round the selected sheet outline. Try Segments,
    a custom profile, Clamp overlap, Reset, Cancel, Apply and Undo/Redo.
    On the folded sheet select its two-face middle edge in Edge mode and choose
    Open interior edges. Its existing border stays open; selecting a one-face
    border edge gives an error. The Bevel modifier inspector offers the same
    boundary modes with explicit vertex/edge masks. Test Save/reopen a copy;
    samples/bevel-boundary.ezee contains the finished comparison. See
    docs/MODELING_BEVEL_BOUNDARY.md.
32. Run START_OBJECT_COMBINE_DEMO.cmd. In Face mode choose Detach faces from
    F3 or Properties, set a name, and try Copy selection, Preview, Cancel,
    Apply, Undo/Redo and Save/reopen. In Object mode select the target, choose
    Attach objects, and check the desired sources. Source mode keeps the
    target's setup; animated/deformed sources need explicit Bake evaluated at
    the current frame. Choose Viewport or Render evaluation when baking.
    Attach removes source objects without welding coincident vertices.
    samples/object-combine.ezee contains the finished result. See
    docs/MODELING_OBJECT_COMBINE.md.
33. Run START_TRANSFORM_FREEZE_DEMO.cmd. In Object mode open Freeze transforms
    from F3 or Properties. Preview and Apply, then inspect the new final XForm
    and identity object transform. Try Undo/Redo, XForm numeric edits, visibility,
    Reset values, Cancel, and Save/reopen. Reset transforms deliberately changes
    placement without compensation. Animated objects require explicit current-
    frame Bake transform animation or Clear transform animation, respectively;
    shape-key animation is retained. samples/transform-freeze.ezee contains the
    finished comparison. See docs/TRANSFORM_FREEZE_RESET.md.
34. Run START_PROPERTY_ANIMATION_DEMO.cmd. Scrub frames 0, 12, and 24 to see
    the modifier shape and shared material change. In Properties open Property
    Animation, choose a supported modifier or material property, set a value
    and Linear/Step interpolation, then key the current frame. Inspect its
    timeline markers, edit or retime a key, Undo/Redo, Save and reopen a copy.
    Remove one key or clear its track to return to the authored base value.
    samples/property-keying-source.ezee contains the setup before property
    animation. See docs/PROPERTY_ANIMATION.md for supported fields and limits.
35. Run START_SIMPLE_DEFORM_DEMO.cmd. Scrub frames 0, 12, and 24 to compare
    Bend, Twist, and Taper. Select a bar and edit its Simple Deform mode,
    local axis, Length, Origin, and Angle/Factor in Properties. Try Reset,
    Update settings, Undo/Redo, Save/reopen, and viewport/render visibility.
    Use Property Animation to edit its angle/factor keys. Clear the track to
    see the authored base amount. Simple Deform moves existing vertices;
    add loops before it for smooth curves. Invalid folds reject atomically.
    See docs/SIMPLE_DEFORM.md for coordinates, normals, and export limits.
36. Run START_UV_TRANSFORM_DEMO.cmd. In Properties expand UV Layout, choose
    Islands, and try U/V Translation, Rotation, signed U/V Scale, and Pivot.
    Click an island; Shift adds and Ctrl subtracts. Drag it or rotate around
    its selected bounds. The 2D layout
    compares source and candidate UVs against the 0–1 tile. Apply commits one
    undo step; Reset discards the draft; Save includes it atomically. In Face
    mode select mapped faces and enable Selected faces only before editing.
    Empty/partly unmapped selections reject without targeting the whole mesh.
    Test Undo/Redo and Save/reopen; samples/uv-transform-source.ezee has the
    original mapping. Checker images are included under samples/textures/.
    Grid pack, Mark seams, Clear seams, and Unwrap islands use the same staged
    controls. Apply or Reset before switching Selection to Corners. Click a
    corner or its face-ID/corner-index row; Shift adds, Ctrl subtracts, and
    repeat clicks cycle coincident handles. Drag selected corners, type exact
    active U/V values, or edit the selected delta. Coincident corners remain
    independent; changing one never welds or moves its seam neighbor. Try
    Reset, Apply UV Corners, Undo/Redo, and Save/reopen. Invalid coordinates
    retain the draft while blocking Apply/Save until corrected or Reset.
    This edits UV0. Conformal unwrap now handles supported curved disk charts;
    arbitrary chart cuts, persisted seam tables, and additional UV sets remain
    planned. See the conformal exercise below and docs/TEXTURES_UV_FULL.md.
37. Run START_LIGHT_PRESETS_DEMO.cmd. Expand Render and choose Studio,
    Three-Point, Product, or Overcast to preview the lighting. Apply render
    settings commits it as one undo step; Reset discards it and Save includes
    the draft atomically. Camera, resolution, sampling, and geometry stay
    unchanged. Try editing a light after the preset, Undo/Redo, Save/reopen,
    and Render PNG. Four reference PNGs are included under samples/.
    The fixed world-space point lights are arranged around the origin.
    Overcast still has hard point-light shadows. The preview includes bounded
    constant-environment IBL; HDR image-based lighting remains planned.
38. Run START_MODELING_WORKFLOWS_DEMO.cmd for the beveled recessed prop,
    START_MODELING_HANDLE_DEMO.cmd for the handle, or
    START_MODELING_CHAIR_DEMO.cmd for the chair. Each sample has matching
    -source.ezee, -base.ezee, .command-log.json, and CPU .png files under
    samples/. Open a base to follow docs/MODELING_WORKFLOWS.md from an empty
    scene, or a source to continue after primitive creation. Use the guide's
    exact numeric values, test Preview/Cancel/Apply, Undo/Redo, Save/reopen,
    and Render PNG. The prop bevels before inset/recess; the chair has square
    edges. These exercises cover the supported workflows and recorded limits.
39. Run START_BEVEL_AFTER_RECESS_DEMO.cmd for the formerly failing order:
    inset, recess, then rounded bevel of the twelve original convex outer
    edges. Open samples/bevel-after-recess-source.ezee to try the last step.
    In Edge mode select the twelve original outer edges and open Bevel with
    width 0.06, segments 3, profile 0.5. Preview, Cancel, Apply, Undo/Redo,
    Save/reopen, and try an invalid zero-width draft. The inner cavity stays
    intact. Plain all-edge Bevel still rejects concave cavity edges; use the
    explicit outer-edge selection in docs/MODELING_BEVEL_AFTER_RECESS.md.
40. Run START_CONNECT_DEMO.cmd. In Edge mode exactly two compatible boundary
    edges are selected on the two-cap source. Choose Connect boundary edges...
    in Properties, inspect the candidate, Cancel, repeat and Apply, then try
    Undo/Redo and Save/reopen a copy. samples/connect.ezee is the completed
    three-face result. This inserts one planar quad; use the next example to
    split and connect edges within existing faces. Curved patches remain
    planned. See
    docs/MODELING_CONNECT.md. examples/connect_model.py verifies the agent
    workflow, save/reopen, history, replay, and rendering.
41. Run START_INTERIOR_CONNECT_DEMO.cmd. Enter Edge mode and choose Connect
    selected edges... in Properties. Try Segments 3 and Slide 0.25, inspect
    the preview, Cancel, repeat and Apply, then Undo/Redo and Save/reopen.
    The inserted connecting edges become selected. samples/interior-connect.ezee
    has alternating material strips to reveal the new cuts. This works only
    on selected edges; it does not grow a loop selection. Branching faces with
    more than two selected edges reject; endpoint faces triangulate to keep
    shared split vertices. See docs/MODELING_CONNECT.md.
42. Run START_TEXTURE_ALPHA_DEMO.cmd. The three panels are Alpha mask, Opaque,
    and Blend from left to right, above a ground plane. In Material preview,
    inspect the texture-shaped holes and their shadows: Alpha mask cuts holes
    below alpha 0.5, Opaque ignores texture alpha, and Blend combines image
    alpha with straight-through Transmission. Select a panel and change
    Material > Blend mode, Opacity, and Blend's Transmission; test draft
    preview, Reset, Apply, Undo/Redo, and Save/reopen. Orbit above the ground
    to check the light passing through the textured holes, then Render PNG
    and compare samples/texture-alpha.png. The texture is included at
    samples/textures/alpha-windows.png so project-relative loading survives
    extraction. Refraction remains planned. examples/texture_alpha_model.py
    generates the sample with the Python agent API.
43. Run START_UV_ISLAND_PACK_DEMO.cmd. Expand UV Layout and choose Pack
    islands. The first two quads are one connected island; the third is
    separate. Preview the layout with Padding 0.08, Apply, then Undo/Redo.
    Select only one of the connected quads and try Selected faces only:
    partial islands reject. Select both to pack that complete island while
    keeping the other unchanged. Reset/Save/reopen preserve the draft rules.
    This preserves each island's shape and seams, with a uniform scale per
    island; different islands can receive different scale factors. See
    docs/TEXTURES_UV_FULL.md and examples/uv_island_pack_model.py.
44. Run START_ANIMATION_DEMO.cmd. In KEYFRAME EDITOR choose a committed
    transform or shape key, then Duplicate key... and an empty target frame.
    Preview duplicate, Apply, Undo/Redo, and Save/reopen. The original stays
    at its frame; the duplicate retains its value and interpolation. Same-frame
    and occupied-frame targets reject. Try a modifier/material property key
    with START_PROPERTY_ANIMATION_DEMO.cmd. See docs/ANIMATION_KEYFRAMES.md.
45. Run START_FACE_ORIENTATION_DEMO.cmd. Expand Viewport display and choose
    Face orientation. The two sheets show blue fronts and red backs; orbit
    below to reverse them. The diagnostic is opaque even for transparent
    materials and X-ray. Try Solid/Material preview again; changing display
    does not dirty the project. See docs/RENDERING.md and samples/face-orientation.png.
46. Run START_QUADRANGULATE_DEMO.cmd. Enter Face mode, select the source
    triangles, and find Quadrangulate in F3 or use Quadrangulate triangles
    beside the face selector. The Operation panel previews Tris to Quads.
    Apply, Undo/Redo, Cancel, and Save/reopen retain the shared draft rules.
    UV/normal seams and different material slots protect shared edges;
    unmatched triangles remain. See docs/MODELING_QUADRANGULATE.md.
47. Run START_MULTI_KEY_RETIME_DEMO.cmd and expand KEYFRAME EDITOR. Select
    several keys and stage a frame offset. Preview and Apply the move, then
    Undo/Redo. An occupied unselected destination rejects the whole move;
    selected keys can move into frames vacated by the same transaction.
    See docs/ANIMATION_KEYFRAMES.md for selection controls and Save/Cancel.
48. Run START_NORMAL_DIAGNOSTICS_DEMO.cmd. Expand Normal diagnostics and enable
    Face normals and Corner / vertex normals. Cyan face rays follow winding;
    magenta rays show split authored/evaluated corner normals. Adjust Normal
    length in world units and Show normals through surfaces. These settings
    are session-only; turn them on again when reopening a project. The PNG
    sample shows the diagnostic. See docs/RENDERING.md for depth/budget limits.
49. Run START_KNIFE_DEMO.cmd. Select the two-face plane and choose Knife / Cut
    in F3 or Properties. Click a point on the left boundary, then its shared
    middle edge, then the right boundary to stage a two-face path. Try Cancel
    or Escape, repeat and press Enter or Apply, then Undo/Redo and Save/reopen.
    For a precise numeric version, reopen samples/knife-source.ezee, open
    Knife / Cut, Clear cuts, and use Add explicit cut twice. Choose Edge point
    for each Start/End: source face 7 joins edge 1-4 at 0.5 to edge 2-5 at 0.5;
    source face 8 joins edge 2-5 at 0.5 to edge 3-6 at 0.5. Apply creates three
    new shared vertices and four faces, with the cut edges selected. Compare
    samples/knife.ezee and knife.png.
    Fractions run from the lower endpoint ID. Only convex planar source faces
    and noncrossing boundary-to-boundary chords are supported; interior
    intersections, concave faces, freehand/projected cut-through, and shape-key
    topology edits remain outside this tool. See docs/MODELING_KNIFE.md.
50. Run START_KEY_TIME_SCALE_DEMO.cmd and expand KEYFRAME EDITOR. Use All
    objects/All properties and Select exact key... to inspect the authored
    subframes. Select several keys using Shift-click, Ctrl-click, or the
    Add/Toggle selection modes, then Retime selected keys... > Scale around
    pivot. Set Pivot frame to 10 and Time scale to 2, Preview retime, Cancel,
    then repeat and Apply retime. Undo/Redo and Save/reopen preserve each key's
    values and interpolation. After undoing, try scale -1 about pivot 10 to
    reverse order; a key exactly on the pivot stays in place. Scale 0 or 1,
    collapsed destinations, and an unselected occupied destination reject
    without changing the document. The playback range is not expanded by
    Apply; inspect out-of-range keys with Select exact key.... See
    docs/ANIMATION_KEYFRAMES.md for selection and close-source tolerance rules.
51. Run START_DEPTH_OF_FIELD_DEMO.cmd. Expand Render > Camera > Depth of field.
    Keep the saved camera pose, compare samples/depth-of-field.png with
    depth-of-field-pinhole.png, and try Render PNG. The teal middle object is
    near the focal plane; the nearer/farther objects blur with nonzero aperture.
    Set Aperture radius to 0, Apply render settings, and Render PNG for a sharp
    pinhole; Undo restores the lens. Change Focus distance and try Reset, then
    repeat and Apply render settings. Test Undo/Redo and Save/reopen. Radius
    is in scene units, not an f-stop; focus distance follows camera forward to
    a perpendicular plane, independently of the look-at target. Use CPU
    Rendered preview to see the lens while navigating; it uses the session view
    pose and may be noisy at its bounded sample count. GPU Solid/Material
    preview stays sharp. Lighting presets retain both lens fields. See
    docs/RENDERING.md and examples/depth_of_field_model.py.
52. Run START_CONFORMAL_UV_DEMO.cmd. In UV Layout > Islands, choose Conformal
    unwrap with Selected faces only off and no active canvas island selection.
    Inspect the source/candidate layout and checker on the curved cylinder
    patch. Reset UV Layout discards it; repeat and Apply Conformal UV Unwrap,
    then Undo/Redo and Save/reopen. Pack islands is a separate next step to fit
    the flattened chart in the tile; compare samples/conformal-uv.ezee, .png,
    and .uv.svg. Try Selected faces only with a partial chart: it must reject
    without changing the UVs. This LSCM solver supports complete mapped open
    disk charts after existing UV seams; closed/annular charts need cuts first.
    Topology stays intact. See docs/TEXTURES_UV_FULL.md and
    examples/conformal_uv_model.py for bounds, seam rules, and replay.
53. Run START_TIMELINE_DRAG_DEMO.cmd and expand KEYFRAME EDITOR. Choose All
    objects/All properties. Drag from empty track space to box visible keys;
    Shift adds and Ctrl toggles. Drag a selected marker horizontally and watch
    the proposed rings and disposable viewport candidate. Release only stages
    the draft: Cancel retime or Escape restores it; repeat and Apply retime to
    commit one undo step. Try Undo/Redo and Save/reopen, and an occupied
    unselected destination to check rejection. Hidden selected tracks move
    with the selection; Clear key selection removes them too. Select exact
    key... and Frame offset provide the keyboard/numeric alternative. See
    docs/ANIMATION_KEYFRAMES.md for cancellation and subframe rules.
54. Run START_BACKGROUND_RENDER_DEMO.cmd. Save a working copy to a new .ezee
    path, then Render PNG. At the top of Properties watch Native render progress and
    the captured camera/frame/output metadata. Orbit or use another UI control
    while rows advance, then Cancel render. The last successful preview and
    existing PNG must remain intact. A second render while one is active
    rejects; after cancellation finishes, start another with fewer samples
    and let it complete. The PNG publishes atomically beside the working copy
    and Show last render reopens the completed image. Changing the scene/frame
    or opening a replacement document discards the old task's late result.
    The separate viewport Rendered preview mode and agent jobs retain their
    own lifecycle. See docs/RENDERING.md and the bundled
    samples/background-render.native-render-jobs.json verification report.

55. Run START_KNIFE_INTERSECTIONS_DEMO.cmd. Activate Knife and stage two
    boundary-to-boundary cuts crossing the same source face. Use right-click
    to end one path and start the next. Preview shares an interior vertex;
    Apply commits all segments in one undo step. Cancel preserves the source.
    The completed nine-quad grid is samples/knife-intersections.ezee. See
    docs/MODELING_KNIFE.md for convex-face and precision limits.
56. Run START_PLANAR_HANDLES_DEMO.cmd. Choose Move (W in the EZEE/Max/Maya
    presets, G in Blender), then drag a colored square between two axis shafts
    to move within XY/XZ/YZ. Use snap to quantize both channels. World/Local
    component orientation also applies; Escape restores the initial draft.
    End-on planes are hidden. See docs/TRANSFORM_PLANAR_HANDLES.md.
57. Run START_OBJ_CONVERSION_DEMO.cmd to inspect a 2-meter box imported from
    centimeter/Y-up source. Open Import, choose samples/obj-conversion.obj,
    set meters per source unit to 0.01 and source up-axis to Y, and import
    into a working scene. The dialog reports the conversion and bounds.
    OBJ defaults remain meters/Z-up; glTF uses its standard units/axis.
    See docs/INTERCHANGE.md and examples/obj_conversion_model.py.
58. Run START_GLB_EXR_EXPORT_DEMO.cmd. The blue beveled cube has a transform
    track; the gold object emits light above display range. The saved camera,
    sampling and lighting match samples/glb-exr-export.png and the scene-linear
    samples/glb-exr-export.exr. Save a working .ezee copy in a different folder,
    then use Render PNG and Render EXR. EXR stores RGB float32 radiance with
    sRGB/Rec.709 primaries, D65 white, and no alpha; the preview uses a display
    transform. View the EXR in a compositor with a linear input transform.
    Export the same project using the .glb extension through the CLI or SDK.
    samples/glb-exr-export.glb contains binary geometry and animation data;
    the GLB exporter also embeds supported base-color PNGs in buffer views.
    See the GLB and EXR commands below and docs/INTERCHANGE.md / RENDERING.md.
59. Run START_VERTEX_SNAPPING_DEMO.cmd. The selected blue cube starts at the
    origin; the orange target has a corner at (3, 0, 0). Enable the separate
    Vertex snap toolbar checkbox, choose Move, and drag the X shaft toward that
    visible committed corner (object 2, source vertex 1). The gizmo pivot is the moving
    anchor. A yellow ring marks the target; the witness square/link shows the
    position allowed by the axis/plane constraint. Snap settings controls the
    acquisition radius, default 12 logical pixels. Check Undo/Redo after a
    drag and Escape during one. Source cage visibility and bounded acquisition
    apply; no x-ray targets. See docs/VERTEX_SNAPPING.md and TRANSFORM_SNAPPING.md.
    Source-edge and surface snapping are exercised in steps 63 and 65.
60. Run START_GRID_SNAPPING_DEMO.cmd. Turn Vertex, Edge and Surface snap off, enable Grid snap,
    and set World grid step to 0.5 m in Snap settings. Drag an axis or planar
    Move handle, then inspect its world coordinates. Grid is absolute to the
    world origin. Rotated Local handles keep their constraint and snap the
    best-conditioned world coordinate(s). Check Escape and Undo/Redo.
    See docs/GRID_SNAPPING.md. Typed numeric transforms remain exact.
61. Run START_MORPH_IMPORT_DEMO.cmd. Scrub frames 0, 6, 12, 18 and 24; Lift
    and Lean overlap additively. In SHAPE KEYS select one, choose Edit target,
    edit its components, Apply, then Finish target editing. Signed weights and
    values above one remain editable. The source and exported GLBs, native
    project and replay journal are included. See docs/GLTF_MORPH_IMPORT.md.
62. Choose Export... beside Import... to write glTF/GLB from the committed
    scene. Read the destination, select Export model, and review counts and
    warnings. Existing files need a separate Replace existing file action.
    Cancel or an edit discards pending output. See docs/NATIVE_EXPORT.md.
63. Run START_EDGE_SNAPPING_DEMO.cmd. The selected blue cube starts at the
    origin. Enable Edge snap and turn Vertex snap off; choose Move and drag
    the X shaft toward the orange plane's long left edge. Its midpoint is
    (3, 0, 0), on object 2's canonical source edge 1-3. The moving gizmo pivot
    acquires the edge interior; an orange ring/tangent and constrained witness
    show the result. Release to reach translation (3, 0, 0), then test Undo/Redo
    and Escape. Snap settings control its 2-64 logical-pixel radius, default 12.
    Toggles and radii persist on this device. Priority is vertex, edge, surface,
    world grid, then increment/free movement. See docs/EDGE_SNAPPING.md and SNAP_PREFERENCES.md.
64. Run START_BOOLEAN_MODIFIER_DEMO.cmd. Select the Boolean target, expand its
    Boolean modifier in Properties, and try Union, Intersection and Difference.
    Validate settings, Apply settings, Cancel settings, Undo/Redo and Save a copy.
    Unhide the retained operand explicitly and move it to edit the live cut.
    The modifier preserves both editable sources; Cut faces chooses target
    material slot 1 in this sample. Use Add Boolean modifier or F3 to configure
    another explicit operand. Open solids, unsupported contacts, empty results
    and precision failures reject with errors. See docs/MODELING_BOOLEAN.md.
65. Run START_SURFACE_SNAPPING_DEMO.cmd. Enable Surface snap in Snap settings
    and turn Vertex and Edge snap off. Choose Move and drag an axis or plane
    handle toward a visible face interior. The cyan witness marks the acquired
    face point; the marker/link shows the constrained pivot and any remaining
    gap. Try perspective and orthographic views, Escape, Undo/Redo, and a
    selected component in rotated Local space. Settings and source targets
    are captured at drag start; camera/frame/selection changes cancel stale
    gestures. Targets are visible committed cages, excluding the moving
    geometry. Radius is 2-64 logical pixels, default 12, persisted on this
    device. See docs/SURFACE_SNAPPING.md and samples/surface-snapping.report.json.
66. Run START_BOUNDED_DEFORM_DEMO.cmd. Scrub frames 0, 12 and 24; inspect a
    bar's Simple Deform modifier. The example uses Z, Length 2 m, Lower -0.6 m,
    Upper 0.8 m and Falloff 0.2 m. Below Lower the cage stays fixed; above Upper,
    Twist/Taper stop accumulating and Bend continues as a straight rotated tail.
    Edit Limit deformation, Lower, Upper and Falloff, then Update settings or
    Save a copy. Try Reset settings, Undo/Redo and reopening the copy. Lower
    must be below Upper; Falloff must be nonnegative and at most half their
    span. An invalid interval or oversized Falloff must preserve the committed
    scene and file while leaving a correctable draft. Angle/Factor remain rates
    over Length, so falloff reduces the accumulated amount. Limits disabled
    retain the unbounded behavior. See docs/SIMPLE_DEFORM.md; the base project,
    replay journal, render and report are samples/bounded-deform*.
67. Run START_MODIFIER_CATALOG_DEMO.cmd. In Object mode open Add Modifier and
    browse Geometry, Deformation, Transform, Normals / Surface, and Boolean.
    Search Chamfer (Bevel), Symmetry (Mirror), Shell (Solidify), TurboSmooth
    (Subdivision), Bend/Twist/Taper (Simple Deform), Transform (XForm), or CSG
    (Boolean). Aliases locate the modifier; choose its mode/settings after Add.
    Check Tab/Space keyboard access, clear the search, then add a modifier,
    reorder it, Undo/Redo and save/reopen a copy. Category groups never reorder
    an existing stack; Apply remains a stack action. Runtime registry metadata
    is available to agents without adding category fields to saved modifiers.
    See docs/MODIFIER_CATEGORIES.md and samples/modifier-catalog.report.json.

F3 and viewport right-click expose the action catalog. See
docs/HUMAN_QUICKSTART.md for exact tool contracts and current restrictions.
Presets cover the current navigation/tool subset; full compatibility is planned.
Open **Autosave...** beside the Keymap controls to configure timed recovery
copies. Recovery files live under the settings directory, are digest-verified,
and are offered after an unclean exit without overwriting the original project.

## Python and agents

Python is optional. In PowerShell, from this extracted folder:

```powershell
$env:PYTHONPATH = "$PWD/python"
$env:EZEE_BINARY = "$PWD/ezee.exe"
python examples/agent_model.py --binary ./ezee.exe --output ./my-model.ezee
```

Run the complete documented agent gate, including journal replay and failure
recovery checks:

```powershell
python examples/agent_workflow.py --binary ./ezee.exe --output ./agent-workflow.ezee
```

For asyncio-based agents, the bundled SDK also exposes `AsyncClient` and
`AsyncRenderJob` without extra dependencies. It wraps the same Rust service,
keeps the event loop responsive, and requires reconnect/session replacement to
be explicit:

```python
import asyncio
from ezee import AsyncClient

async def main():
    async with AsyncClient(binary="./ezee.exe") as app:
        cube = await app.create_cube("Async cube")
        job = await app.render_start("./async-preview.png", overwrite=True)
        result = await job.wait(timeout=120)
        print(cube, result["state"])

asyncio.run(main())
```

Save that snippet as `async_example.py`, then run `python async_example.py`.

`Client.create_cube()` returns an integer-compatible `ObjectHandle`. It keeps
only the stable object ID and client, so `cube.inspect()`, `cube.evaluate()`,
`cube.inset(...)`, `cube.extrude(...)`, and `cube.add_bevel(...)` operate on
current scene state without copying the object snapshot. `ModifierHandle`
offers `data()`, `move()`, `set()`, `apply()`, and `remove()`. Existing code
that passes IDs to client methods continues to work, and `AsyncClient` returns
awaitable `AsyncObjectHandle` values.

Read the compatibility contract before integrating a client with
`ezee.exe compatibility --json`. The same contract is available through
Python `Client.compatibility()` and MCP `ezee_compatibility`. See
`docs/AGENT_WORKFLOW.md` for the sequence and recovery rules.

Discover the combined public catalog with `ezee.exe registry --json`.
Python exposes `Client.registry()` and MCP exposes the read-only
`ezee_registry` tool. `BUILD_INFO.json` records this build's scene-command and
native-action counts; use `include_schemas=true` or a named lookup for complete
command schemas. The generated catalog is in `docs/REGISTRY_REFERENCE.md`.

Audit the packaged modifier categories against this CLI without editing a scene:

```powershell
python tools/audit_modifier_categories.py --cli .\ezee.exe --require-metadata
```

Bundle and restore a project handoff, including its referenced textures:

```powershell
python -m ezee.project pack .\my-model.ezee .\my-model.ezee-pack
python -m ezee.project unpack .\my-model.ezee-pack .\my-model-restored
```

The pack command records SHA-256 checksums and fails on missing textures unless
`--allow-missing` is supplied. Unpack verifies the project ID/schema and refuses
to overwrite an existing output file unless `--overwrite` is explicit.

Run START_EZEE_AGENT.cmd to enable editing the visible document. Connect with
Client(bridge="C:/path/to/extracted/folder/agent-bridge.json") or configure an
MCP client to run python -m ezee.mcp --bridge with that absolute descriptor
path. Keep this descriptor local; it contains the session token. Once attached,
`app.native_action("ui.frame_all")` executes a catalog action in the visible
editor; MCP exposes the same operation as `ezee_action`. Both calls require the
current project ID and revision and reject pending human drafts with `ui_busy`.
Headless MCP uses python -m ezee.mcp --binary with the absolute ezee.exe path.
The MCP `tools/list` response includes Rust-backed `outputSchema` contracts
for `ezee_execute`, history, document save/open, command-log reads, and the
asynchronous render-job tools, plus inspection, object, edge, material,
evaluation, asset, render-artifact, interchange-report, and command-log read
tools; validate `structuredContent` against these schemas when building an
agent integration. MCP ezee_render also accepts include_image=true to return
an inline PNG alongside the metadata; the default remains metadata only.
See docs/MCP_VISUAL_REVIEW.md for its bounded response contract.

## glTF

```powershell
.\ezee.exe import-gltf input.gltf imported.ezee
.\ezee-app.exe --project imported.ezee
.\ezee.exe export-gltf imported.ezee exported.gltf
.\ezee.exe export-gltf imported.ezee exported.glb
```

Use the native Import... panel for OBJ/glTF/GLB; the Open control opens .ezee.
Existing project-relative PNG/JPEG base-color textures are embedded in glTF
exports. Missing or unsupported images produce explicit factor-only warnings.
See docs/INTERCHANGE.md for the supported subsets. GLB import and export use
the same API and infer the container from the extension. Editable additive
POSITION targets/defaults/weight animation import through both containers;
NORMAL/TANGENT targets and skins remain unsupported. Supported PNG/JPEG base-color image imports are stored
inside schema 22 projects and journals, including unsaved scenes and Save As
to a different directory. Unsupported texture features give explicit warnings.

## GLB and linear EXR exercise

From this extracted folder, choose new output paths:

```powershell
.\ezee.exe export-gltf .\samples\glb-exr-export.ezee .\my-export.glb
.\ezee.exe import-gltf .\my-export.glb .\my-reimport.ezee
.\ezee.exe render .\samples\glb-exr-export.ezee .\my-linear.exr --frame 6
.\ezee.exe render-range .\samples\glb-exr-export.ezee .\my-exr-frames --start 0 --end 12 --step 12 --format exr
```

Still rendering refuses an existing output. render-range supports an explicit
overwrite option. GLB export atomically replaces its named output after
success. Rendering/export do not change the saved scene, frame, settings or
history. To recreate the scene, journal, display PNG and float EXRs with the
shipped SDK, run:

```powershell
$env:PYTHONPATH = "$PWD/python"
python examples/glb_exr_export_demo.py --binary ./ezee.exe --output ./my-export-demo.ezee
```

The returned report records independent container/header checks and the
source journal. It is evidence for that execution. The bundled precomputed
frames are samples/glb-exr-export-frames/frame_000000.exr and frame_000001.exr.

## Current limits and feedback

This is an early development slice. Modeling supports a bounded polygon
subset; many advanced editing tools, full rigging, graph/clip editors, and
production renderer features remain on the roadmap. Complete source-application
hotkey parity is pending. Vertex/edge/surface snapping uses frozen committed
cages and opaque source visibility; evaluated modifier output is not a snap
target. Bounded deformers move existing vertices and need sufficient axial
segments. General Booleans reject unsupported contacts and numerical failures.
The included reports record automated executions; human modeling and real
Windows input acceptance remain separate release work.

For an issue, keep a copy of the project and note the action, selected mode,
keymap, expected result, actual result, and any status-bar or console error.
Include the package name, archive checksum, BUILD_INFO.json, OS/GPU/driver,
and smallest reproduction. See docs/SUPPORT_POLICY.md for the full checklist.
'@
$manifest = [ordered]@{
    package = $PackageName
    built_at_utc = [DateTime]::UtcNow.ToString("o")
    configuration = $BinaryDirectory
    platform = "windows-x64"
    native_schema = $compatibility.project.writable_schema_version
    command_count = $registry.counts.commands
    public_registry_version = $registry.version
    public_registry_entry_count = $registry.counts.entries
    native_action_count = $registry.counts.actions
    sample_artifacts = @(
        foreach ($relative in @(
            "samples/glb-exr-export.ezee", "samples/glb-exr-export.glb",
            "samples/glb-exr-export.exr", "samples/glb-exr-export.png",
            "samples/glb-exr-export-base.ezee", "samples/glb-exr-export.command-log.json",
            "samples/glb-exr-export.report.json", "samples/glb-exr-export-frames/frame_000000.exr",
            "samples/glb-exr-export-frames/frame_000001.exr",
            "samples/vertex-snapping.ezee", "samples/vertex-snapping.png",
            "samples/edge-snapping.ezee", "samples/edge-snapping.png", "samples/edge-snapping.report.json",
            "samples/surface-snapping.ezee", "samples/surface-snapping.png", "samples/surface-snapping.report.json",
            "samples/bounded-deform.ezee", "samples/bounded-deform-base.ezee",
            "samples/bounded-deform.command-log.json", "samples/bounded-deform.png", "samples/bounded-deform.report.json",
            "samples/modifier-catalog.ezee", "samples/modifier-catalog.png", "samples/modifier-catalog.report.json",
            "samples/boolean-modifier.ezee", "samples/boolean-modifier-source.glb",
            "samples/boolean-modifier-base.ezee", "samples/boolean-modifier.command-log.json",
            "samples/boolean-modifier.png", "samples/boolean-modifier.report.json",
            "samples/morph-import.ezee", "samples/morph-import-base.ezee",
            "samples/morph-import.command-log.json", "samples/morph-import-source.glb",
            "samples/morph-import.glb", "samples/morph-import.report.json"
        )) {
            $file = Get-Item -LiteralPath (Join-Path $package $relative) -ErrorAction SilentlyContinue
            if ($file -and -not $file.PSIsContainer) {
                [ordered]@{
                    path = $relative
                    size = $file.Length
                    sha256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
                }
            }
        }
    )
    performance_evidence = $(if ($performanceSource) { "evidence/alpha-performance.json" } else { $null })
    performance_baseline = $(if ($performanceBaselineSource) { "evidence/alpha-performance-before.json" } else { $null })
    binaries = @(
        foreach ($name in @("ezee.exe", "ezee-app.exe")) {
            $file = Get-Item -LiteralPath (Join-Path $package $name)
            [ordered]@{
                name = $name
                size = $file.Length
                sha256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
            }
        }
    )
}
Write-PackageText "BUILD_INFO.json" ($manifest | ConvertTo-Json -Depth 6)
Compress-Archive -LiteralPath $package -DestinationPath $archive -CompressionLevel Optimal
$hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
[System.IO.File]::WriteAllText("$archive.sha256", "$hash  $PackageName.zip`r`n", $utf8)
Get-Item -LiteralPath $archive | Select-Object FullName, Length
Write-Output "SHA-256: $hash"
