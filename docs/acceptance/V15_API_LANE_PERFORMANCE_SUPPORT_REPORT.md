# V15 performance and support evidence — current workspace candidate

**Date:** 2026-11-01  
**Status:** measured development evidence; no support or public-alpha gate is
closed.

This report records fresh, non-building runs against the current workspace
release binaries. It supplements the frozen packaged V15 report; it does not
replace the packaged-candidate hashes or its fresh-extraction verification.

## Candidate and host

| Item | Observed value |
|---|---|
| CLI | `target/release/ezee.exe` |
| CLI SHA-256 | `5086e477133c3a2de3a02724ae701ed182630c319c7a50c918b8e84a066ee6f7` |
| Native app | `target/release/ezee-app.exe` |
| Native app SHA-256 | `ab01164cb263c9051cb711422bdba9f5b0817d1ca5f3b79db1f274924e39f182` |
| OS | Windows 10 Pro 22H2, build 19045, x64 |
| CPU | Intel Core i9-10980XE, 36 logical processors |
| GPU | NVIDIA GeForce RTX 3090 Ti, driver 32.0.15.7247 |
| Native backend | Vulkan |
| Python | 3.10.4 |

The app hash above is also recorded in the machine-readable metadata. The
spaces in the display table are presentation-only; use the metadata and the
benchmark JSON as hash authority.

The frozen packaged V15 final reference remains CLI
`11968dd9551f5c272ded8e99c62d396fea6b0cfc2defd09ed9b76e226f8a2983` and app
`385dd3b9e5fb554e215079fa5e11ac200a3ed015813ba42212e6aafa6669d240`.

## Headless release measurements

Harness: [`tools/benchmark_alpha.py`](../../tools/benchmark_alpha.py), version
2, three repeats, 24 separate 64×64 plane grids, 101,400 vertices and
196,608 triangles before the modifier cube. The run includes deterministic
contract, save/reopen, and render checks.

| Workload | Median | p95 | Notes |
|---|---:|---:|---|
| Empty service lifecycle with two inspects | 8.289 ms | 93.302 ms | Includes process launch, SDK setup, inspect, and teardown |
| Dense scene construction batch | 1,002.980 ms | 1,002.980 ms | One construction sample |
| Source summary | 105.350 ms | 105.941 ms | 24 dense planes |
| Viewport summary | 260.655 ms | 391.093 ms | Evaluated read |
| Bounded source snapshot | 131.777 ms | 137.156 ms | Fixed response budgets |
| Bevel modifier add | 1,073.177 ms | 1,112.564 ms | Transaction and validation included |
| Bevel modifier evaluation | 0.745 ms | 0.821 ms | Small cube response |
| Dense project save | 945.971 ms | 1,021.510 ms | Serialization and disk write included |
| Small-cube render | 43.530 ms | 206.190 ms | Complete 64×48 PNG output |

The normalized contract hash is
`3ec4e91fb7d0cb690ab68b8edf1f3922bdbb35fcc8bd961460573397c1f2b8fa`. The
fresh record is [`alpha-performance-api-lane-20261101.json`](../../artifacts/alpha-performance-api-lane-20261101.json)
and its SHA-256 is
`509baa52188d177ebecd4f21f2744c3764c7e261cdd1885792f9981e73d76d8c`.

The comparison against the packaged V15 headless record has equal normalized
contracts. Descriptive median changes in this run are: source summary +17.2%,
viewport summary +10.7%, bounded snapshot +13.1%, modifier add +13.3%, save
+2.4%, and render +29.2%. Three samples and a single construction sample do not
establish statistical significance or a latency pass.

Comparison record: [`alpha-performance-comparison-api-lane-v15-20261101.json`](../../artifacts/alpha-performance-comparison-api-lane-v15-20261101.json).

## Native scripted measurements

Harness: [`tools/benchmark_native.py`](../../tools/benchmark_native.py), version
2, release configuration, 320-side deformed terrain fixture with 103,041
vertices and 204,800 triangles, three warm/action repeats. The probe uses
scripted native calls and sends no OS pointer or keyboard input.

| Startup scene | First UI/viewport completion | Warm update median | Apply median | Save median | Small render median |
|---|---:|---:|---:|---:|---:|
| Default cube | 846.700 ms | 33.174 ms | 912.513 ms | 1,561.261 ms | 44.252 ms |
| Empty scene | 734.222 ms | 33.709 ms | 828.378 ms | 1,368.870 ms | 32.041 ms |

The default-scene record is
[`native-performance-api-lane-default-20261101.json`](../../artifacts/native-performance-api-lane-default-20261101.json)
(SHA-256 `a5c7043fe89ca1a43caf4995458f151168a6d33b0ee1bdaafebfc2d5c20780d7`).
The empty-scene record is
[`native-performance-api-lane-empty-20261101.json`](../../artifacts/native-performance-api-lane-empty-20261101.json)
(SHA-256 `8746dd994dd7166fab143d5a5f28688802f556882aedd2f432dd3391f263e1e5`).

Both records pass their preservation checks. They explicitly leave
`native_os_input_verified`, `presentation_fps_verified`,
`interactive_startup_verified`, `startup_cache_state_verified`, and
`public_alpha_gates_complete` false. The measured first-completion values are
probe timings, not interactive-startup budgets; Save and Render include their
synchronous output work.

## Support matrix decision boundary

| Configuration | Evidence status | Claim permitted by this report |
|---|---|---|
| Windows 10 Pro 22H2 build 19045 x64 + RTX 3090 Ti / driver 32.0.15.7247 / Vulkan | Fresh headless and scripted-native runs | Reference configuration only |
| Windows 11 x64 | Not run | No support claim |
| Windows 10 lower-memory discrete or integrated GPU | Not run | Hardware floor undecided |
| Alternative wgpu backend | Not run | No backend-parity claim |
| Linux/macOS native UI | Not run | Outside current native candidate scope |
| Headless CLI/CPU renderer on another host | No complete matrix | Experimental, run-specific evidence required |

The RTX 3090 Ti and this Windows build are observations, not minimum
requirements. A successful launch on another machine would not establish
support. The minimum Windows build, GPU/VRAM/driver floor, Windows 11 scope,
backend policy, update policy, issue contact, and response commitment remain
open as required by [`SUPPORT_POLICY.md`](../SUPPORT_POLICY.md).

Machine-readable binding for these runs:
[`performance-support-api-lane-20261101.json`](../../artifacts/performance-support-api-lane-20261101.json)
(SHA-256 `f4f519fc9248b81294f0aae3127458b972f8a82c3c6fcefdf888e755867c39a6`).

## Gate state

```json
{
  "qualified_responsiveness_passed": false,
  "presentation_fps_verified": false,
  "native_os_input_verified": false,
  "interactive_startup_verified": false,
  "supported_platform_matrix_complete": false,
  "public_support_policy_finalized": false,
  "public_alpha_gates_complete": false
}
```

The measurements provide useful baselines for the next optimization pass. They
do not close the 100 ms committed-edit target, native input, presented FPS,
reader/expert, minimum-support, or public-alpha gates.

## Rebuilt native refresh after accessibility integration

The accessibility lane changed native source after the first report. The
locked release build was rebuilt and rerun with the same benchmark harness,
fixture, host, and three-repeat policy. The current app SHA-256 is
`2d9c46faa87cf6146f031f56b519466d2071699ba63f8155c875ee97c5d08863`.

| Startup scene | First UI/viewport completion | Warm update median | Apply median | Save median | Small render median |
|---|---:|---:|---:|---:|---:|
| Default cube | 889.268 ms | 31.522 ms | 821.294 ms | 1,379.576 ms | 34.299 ms |
| Empty scene | 1,013.832 ms | 37.447 ms | 933.522 ms | 1,318.381 ms | 49.567 ms |

The current raw reports are [`native-performance-accessibility-lane-default-20261101.json`](../../artifacts/native-performance-accessibility-lane-default-20261101.json)
(SHA-256 `68c9342952a0404dc406d10a3b86e8833b14aed3cccf9833ae0a085aa4ab7b99`)
and [`native-performance-accessibility-lane-empty-20261101.json`](../../artifacts/native-performance-accessibility-lane-empty-20261101.json)
(SHA-256 `5e9dd5423da159838fe766a1eb4f6dd034d171ca562793bf10e1f8462fe96e4`).
They pass the same preservation and metadata checks and keep all release gates
false. These values remain scripted native timings; they exclude OS input,
compositor presentation, FPS, and screen-reader behavior.
