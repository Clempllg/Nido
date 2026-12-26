# llama-server device discovery

Nido pins llama.cpp `b13263` (commit `0c3b2052564943d0020427d7b6b8f18bde41d1e4`). Device output depends on the selected backend and the available hardware.

## Captures

The [Windows diagnostic](https://github.com/Clempllg/Nido/actions/runs/50555619725) built the pinned x64 sidecar on Windows Server 2025 using Nido's build script, MSVC 19.52.37032.0 and Vulkan SDK 1.4.370.0. The video adapter inventory reported `Microsoft Hyper-V Video`. All three commands exited successfully. `--list-devices` returned `Available devices:` followed by `(none)` on stdout and empty stderr.

| Command | Stdout | Stderr |
| --- | --- | --- |
| `--version` | [stdout][win-version-out] | [stderr][win-version-err] |
| `--help` | [stdout][win-help-out] | [stderr][win-help-err] |
| `--list-devices` | [stdout][win-devices-out] | [stderr][win-devices-err] |

The Windows text was recovered from the CI log with normalized line endings and trailing whitespace. This host had the Vulkan loader installed by the SDK. For GPU captures, record both streams, exit status, GPU and driver alongside the OS and sidecar provenance.

### Windows laptop with NVIDIA and Intel GPUs

Captured with `scripts/windows-validate.ps1` on Windows 11 Home 10.0.26300 x64, Core i9-14900HX, with both GPUs present:

| GPU | Driver |
| --- | --- |
| NVIDIA GeForce RTX 5070 Laptop GPU | NVIDIA 621.47 (Windows driver 32.0.16.2147) |
| Intel UHD Graphics (integrated) | 32.0.101.7088 |

The sidecar was built by `scripts/build-llama-server.ps1` from `b13263` (commit `0c3b205`) with MSVC 19.44.35230.0 and Vulkan SDK 1.4.370.0. All three commands exited 0. The `--help` text matches the hosted capture, apart from line endings.

| Command | Stdout | Stderr |
| --- | --- | --- |
| `--version` | [stdout][laptop-version-out] | [stderr][laptop-version-err] |
| `--help` | [stdout][laptop-help-out] | [stderr][laptop-help-err] |
| `--list-devices` | [stdout][laptop-devices-out] | [stderr][laptop-devices-err] |

The official ggml-org `b13263` CUDA 13.5 x64 release (Clang 22.1.8), run on the same machine, also exited 0 with empty stderr and listed only `CUDA0: NVIDIA GeForce RTX 5070 Laptop GPU (8123 MiB, 7013 MiB free)`. This CUDA listing has no committed fixture.

### macOS

On macOS 27.3 (26C62), the local sidecar reported the same upstream commit and successfully listed the machine’s Apple M5 Pro Metal GPU (16 cores per system profiler). The [stdout][mac-out] also lists Accelerate BLAS. The [stderr][mac-err] is empty.

## Device names, memory and classification

The [pinned argument implementation](https://github.com/ggml-org/llama.cpp/blob/0c3b2052564943d0020427d7b6b8f18bde41d1e4/common/arg.cpp#L1169-L1192) prints each backend's device ID, description, total memory and free memory in MiB. The fields omit a stable hardware identifier and the integrated or discrete device type.

The [pinned Vulkan implementation](https://github.com/ggml-org/llama.cpp/blob/0c3b2052564943d0020427d7b6b8f18bde41d1e4/ggml/src/ggml-vulkan/ggml-vulkan.cpp#L17760-L17795) uses the driver's memory budget extension where available and reports the heap size as free otherwise. It sums all heaps for integrated GPUs, so those figures can include shared system memory. These details come from source inspection.

On the laptop above, the NVIDIA total was 7891 MiB with Vulkan and 8123 MiB with CUDA, while `nvidia-smi` reported 8151 MiB. Task Manager showed 8.0 GB of dedicated memory with 301 MB reserved by the hardware; 8192 - 301 is exactly the Vulkan total, so Vulkan appears to exclude that reserve. The `nvidia-smi` and CUDA differences were not investigated. The Intel GPU's 16245 MiB is shared system memory, not dedicated VRAM: Task Manager listed 15.9 GB of shared memory and no dedicated memory for it. Free memory is a snapshot and varies with what else is running. The Vulkan driver names the Intel GPU `Intel(R) RaptorLake-S Mobile Graphics Controller`, not `Intel UHD Graphics`.

## Decision

Device name plus total and free memory is not enough on its own, because it does not say whether the memory is dedicated. NVML and the registry are not needed either: Nido keeps the `Vulkan<n>` rows, then reads each physical device type through Vulkano and matches it by Vulkan device name ([`device_list.rs`](../crates/nido-core/src/hardware/device_list.rs)). Only a discrete GPU type counts as dedicated. If a name has no match or its matches disagree, detection returns an error. The Vulkan total of the largest dedicated GPU is used as VRAM.

On the laptop, `nido-cli hardware` classified the NVIDIA GPU as dedicated and the Intel GPU as shared.

## Untested configurations

| Configuration | Status |
| --- | --- |
| AMD GPU | Not tested: no hardware available |
| Intel integrated graphics as the only GPU | Not tested: only observed alongside the NVIDIA GPU |
| Physical machine with no GPU | Not tested: no hardware available (the hosted runner is a virtual machine) |
| Windows without a Vulkan loader | Not tested: both Windows hosts had a loader |

## Windows model load

The [earlier Windows CI run](https://github.com/Clempllg/Nido/actions/runs/50552264626) installed the Vulkan build of the sidecar, loaded `stories260K.gguf` on CPU, and generated eight tokens.

For #52, the Nido app (development build, sidecar from `scripts/build-llama-server.ps1`) then loaded two models on the laptop above and completed one long answer with each. Layer counts come from the sidecar log, GPU use from `nvidia-smi`.

| Model | `-ngl` sent by Nido | Layers on the GPU | GPU use while generating | VRAM in use | Tokens generated |
| --- | --- | --- | --- | --- | --- |
| Qwen3-4B Q4_K_M | `all` | 37/37 | 88-96% | about 4.4 GiB | 2155 |
| Qwen3-14B Q4_K_M (larger than VRAM) | `26` | 26/41 | 42% on average, up to 68%, with CPU use averaging 56% | about 6.3 GiB | 2038, at 9.0 tokens/s |

Neither run showed an out-of-memory error. The 4B `-ngl` value and layer count both come from a second load of the same model with verbose logging. The first 4B run has no log; it completed without a visible error. With `-ngl all`, which the benchmark script passed and the app did not, the 14B fails to load on Vulkan (`ErrorOutOfDeviceMemory`). The installed bundle was not tested on this machine; only the development build was.

[win-version-out]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-version.stdout.txt
[win-version-err]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-version.stderr.txt
[win-help-out]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-help.stdout.txt
[win-help-err]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-help.stderr.txt
[win-devices-out]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-list-devices.stdout.txt
[win-devices-err]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-list-devices.stderr.txt
[laptop-version-out]: ../crates/nido-core/tests/fixtures/llama-server/windows-rtx5070-laptop-version.stdout.txt
[laptop-version-err]: ../crates/nido-core/tests/fixtures/llama-server/windows-rtx5070-laptop-version.stderr.txt
[laptop-help-out]: ../crates/nido-core/tests/fixtures/llama-server/windows-rtx5070-laptop-help.stdout.txt
[laptop-help-err]: ../crates/nido-core/tests/fixtures/llama-server/windows-rtx5070-laptop-help.stderr.txt
[laptop-devices-out]: ../crates/nido-core/tests/fixtures/llama-server/windows-rtx5070-laptop-list-devices.stdout.txt
[laptop-devices-err]: ../crates/nido-core/tests/fixtures/llama-server/windows-rtx5070-laptop-list-devices.stderr.txt
[mac-out]: ../crates/nido-core/tests/fixtures/llama-server/macos-metal-m5-pro.stdout.txt
[mac-err]: ../crates/nido-core/tests/fixtures/llama-server/macos-metal-m5-pro.stderr.txt
