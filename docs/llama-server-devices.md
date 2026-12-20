# llama-server device discovery

Nido pins llama.cpp `b13263` (commit `0c3b2052564943d0020427d7b6b8f18bde41d1e4`). Device output depends on the selected backend and the available hardware.

## Captures

The [Windows diagnostic](https://github.com/Clempllg/Nido/actions/runs/50555619725) built the pinned x64 sidecar on Windows Server 2025 using Nido's build script, MSVC 19.52.37032.0 and Vulkan SDK 1.4.370.0. The video adapter inventory reported `Microsoft Hyper-V Video`. All three commands exited successfully. `--list-devices` returned `Available devices:` followed by `(none)` on stdout and empty stderr.

| Command | Stdout | Stderr |
| --- | --- | --- |
| `--version` | [stdout][win-version-out] | [stderr][win-version-err] |
| `--help` | [stdout][win-help-out] | [stderr][win-help-err] |
| `--list-devices` | [stdout][win-devices-out] | [stderr][win-devices-err] |

The Windows text was recovered from the CI log with normalized line endings and trailing whitespace. This host had the Vulkan loader installed by the SDK. NVIDIA, AMD, Intel integrated graphics, and Windows without a Vulkan loader remain untested. For GPU captures, record both streams, exit status, GPU and driver alongside the OS and sidecar provenance.

On macOS 27.3 (26C62), the local sidecar reported the same upstream commit and successfully listed the machine’s Apple M5 Pro Metal GPU (16 cores per system profiler). The [stdout][mac-out] also lists Accelerate BLAS. The [stderr][mac-err] is empty.

## Device names, memory and classification

The [pinned argument implementation](https://github.com/ggml-org/llama.cpp/blob/0c3b2052564943d0020427d7b6b8f18bde41d1e4/common/arg.cpp#L1169-L1192) prints each backend's device ID, description, total memory and free memory in MiB. The fields omit a stable hardware identifier and the integrated or discrete device type.

The [pinned Vulkan implementation](https://github.com/ggml-org/llama.cpp/blob/0c3b2052564943d0020427d7b6b8f18bde41d1e4/ggml/src/ggml-vulkan/ggml-vulkan.cpp#L17760-L17795) uses the driver's memory budget extension where available and reports the heap size as free otherwise. It sums all heaps for integrated GPUs, so those figures can include shared system memory. These details come from source inspection. Physical Windows GPU captures are still needed to verify the reported values.

For #46, Vulkano enumerates physical device types and matches them to sidecar rows by Vulkan device name. If a name has no match or its matches disagree on the classification, detection returns an error. This approach requires neither NVML nor registry access.

## Windows model load

The [earlier Windows CI run](https://github.com/Clempllg/Nido/actions/runs/50552264626) installed the Vulkan build of the sidecar, loaded `stories260K.gguf` on CPU, and generated eight tokens. #52 still needs a Windows GPU run that loads a small model through the Nido app and confirms Vulkan offload.

[win-version-out]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-version.stdout.txt
[win-version-err]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-version.stderr.txt
[win-help-out]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-help.stdout.txt
[win-help-err]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-help.stderr.txt
[win-devices-out]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-list-devices.stdout.txt
[win-devices-err]: ../crates/nido-core/tests/fixtures/llama-server/windows-hosted-list-devices.stderr.txt
[mac-out]: ../crates/nido-core/tests/fixtures/llama-server/macos-metal-m5-pro.stdout.txt
[mac-err]: ../crates/nido-core/tests/fixtures/llama-server/macos-metal-m5-pro.stderr.txt
