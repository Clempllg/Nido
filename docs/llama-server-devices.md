# llama-server device discovery

Nido pins llama.cpp `b13263` (commit `0c3b2052564943d0020427d7b6b8f18bde41d1e4`). Device output is backend- and machine-dependent; do not assume a Metal capture describes Windows Vulkan.

## Captures

On 2026-12-20, the local `llama-server-aarch64-apple-darwin` reported `version: 1.1.1-dev (build 1, commit 0c3b205)` and was run with `--list-devices` on macOS 27.3 (26C62), Apple M5 Pro, 16 GPU cores. The command exited successfully. Its [stdout](../crates/nido-core/tests/fixtures/llama-server/macos-metal-m5-pro.stdout.txt) and empty [stderr](../crates/nido-core/tests/fixtures/llama-server/macos-metal-m5-pro.stderr.txt) are preserved verbatim. It includes a Metal GPU and an Accelerate BLAS device; a consumer must not count every listed device as a GPU. This is comparative evidence only, not a Windows fixture.

Windows captures for NVIDIA, AMD, Intel integrated graphics, and a machine without a compatible GPU are still needed. A hosted runner without a GPU cannot substitute for the three hardware captures. Capture `--version`, `--help`, and `--list-devices`, preserving stdout, stderr, and exit status separately, alongside OS, GPU, driver, build options and binary provenance. Do not include machine-identifying information.

## Decision and limitations

The listing provides backend device names and reported total/free memory, but it does not expose a stable hardware identity or integrated/discrete classification in its rows. It is therefore not sufficient on its own for robust Windows GPU matching or classification. Do not infer the hardware class from vendor name. Additional platform enumeration is needed for those properties; whether NVML or registry access is necessary remains unproven.

In the pinned Vulkan implementation, the free value uses the memory budget extension when available; without it, the implementation adds the heap size as free. It is consequently not always a measurement of currently available memory. For integrated GPUs the implementation sums all heaps, so the resulting figures should not be treated as dedicated VRAM. See [the pinned implementation](https://github.com/ggml-org/llama.cpp/blob/0c3b2052564943d0020427d7b6b8f18bde41d1e4/ggml/src/ggml-vulkan/ggml-vulkan.cpp#L17760-L17795). These are source observations, not Windows hardware validation.

The [Windows CI run](https://github.com/Clempllg/Nido/actions/runs/50552264626) built the Vulkan sidecar and loaded a small model on CPU; it did not demonstrate GPU inference or launch the GUI. A Windows machine with a supported GPU is still required to validate Vulkan model loading and the app flow.

The Windows implementation uses Vulkano enumeration to obtain hardware type and checks matching Vulkan devices by name. Missing matches and ambiguous matches with disagreeing classifications remain unknown; they must not be guessed. This path does not require NVML or registry access for classification. The pinned [argument implementation](https://github.com/ggml-org/llama.cpp/blob/0c3b2052564943d0020427d7b6b8f18bde41d1e4/common/arg.cpp#L1169-L1192) defines the printed fields.

The hosted Windows CI installs the Vulkan SDK and loader before running the sidecar. A Windows installation without a Vulkan loader has not been tested by that run.

On the [Windows hosted runner diagnostic](https://github.com/Clempllg/Nido/actions/runs/50555619725) on 2026-12-20, the pinned Vulkan sidecar was built with Nido's Windows build script and Vulkan SDK 1.4.370.0. The video adapter inventory reported `Microsoft Hyper-V Video`. `--version`, `--help`, and `--list-devices` all exited 0; the latter printed `Available devices:` followed by `(none)` on stdout, with empty stderr. The [listing](../crates/nido-core/tests/fixtures/llama-server/windows-hosted-list-devices.stdout.txt), help and version streams are preserved as text reconstructed from the CI log (line endings and trailing whitespace normalized; not a byte-for-byte capture). The version reported commit `0c3b205` and MSVC 19.52.37032.0 for x64. This is a no-compatible-device observation, not evidence for a particular GPU vendor or a machine without a Vulkan loader.
