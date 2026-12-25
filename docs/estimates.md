# Model estimates

For unified memory and CPU-only systems, estimates use the existing single-pool memory and speed rules. For a discrete GPU, the budget is usable system RAM plus dedicated VRAM. Live discrete estimates use available system RAM, capped at physical RAM, and leave the currently loaded model’s possible RAM contribution uncredited because its split is unknown. The VRAM budget uses reported capacity.

The estimator reserves runtime overhead in VRAM when offloading and divides weights and KV cache evenly across transformer layers. It fits as many whole layers as the remaining VRAM permits. If no layer fits on the GPU, it charges all allocations to system RAM. This is an approximation: actual layer sizes, runtime allocations, and VRAM availability can differ. With GPU layers set to Auto on a discrete machine, Nido passes this layer count to llama-server. When a discrete machine offloads 0 layers, Nido does not pass `--device none`, so the real speed may be lower than the estimate; this was not measured in the app.

Decode speed is the memory bandwidth divided by the weight size, times an efficiency coefficient. The coefficient is 0.62 for inference on the CPU and 0.65 otherwise (unified memory including Metal, and GPUs with any backend). A single pool uses 0.62 only on a CPU-only machine where no GPU device is listed; a CPU-only profile with an integrated GPU keeps 0.65, because llama-server would offload to that GPU and this case was not measured. A discrete estimate adds the GPU and CPU weight read times, each with its own coefficient (0.65 for the bytes in VRAM, 0.62 for the bytes in system RAM). If a tier holding weights has an unknown or invalid bandwidth, speed is unknown. A tier with no weights does not require a bandwidth. On Windows discrete machines, RAM bandwidth comes from the installed modules and VRAM bandwidth from [the GPU table](gpu-bandwidth.md); either can be unknown.

Discrete ratings apply the existing total-memory and speed thresholds: Good requires at most 70% of the combined budget and at least 20 tokens/s; Fair requires at most 90% and at least 8 tokens/s; otherwise a fitting model is Poor. Good additionally requires all layers in VRAM; partial offload can be at most Fair. A model is Won't fit if its allocation exceeds either tier's capacity, including layer granularity. When speed is unknown, the memory and full-offload conditions alone determine the rating. Variant selection continues to prefer the highest-quality Good variant, then the highest-quality Fair variant.

## Measurements

The 0.62 CPU coefficient and its tolerance of ±15% come from one machine, one model family (Qwen3) and one quantization (Q4_K_M). The tolerance was fitted on the same data it is compared with below, so this is not an independent validation. No GPU coefficient is derived: NVIDIA publishes no [memory bandwidth for this laptop GPU](https://www.nvidia.com/en-us/geforce/laptops/compare/) (only capacity, type and bus width), so it stays out of [the GPU table](gpu-bandwidth.md) and 0.65 remains unverified for Vulkan and CUDA. Nothing here measures Metal.

### Setup

- Windows 11 Home (build 26300), Intel Core i9-14900HX (24 inference threads).
- 2 x 16 GB DDR5-5600, 89.6 GB/s theoretical.
- GeForce RTX 5070 Laptop GPU, 8 GB, NVIDIA driver 621.47.
- llama.cpp b13263, context 4096. CPU and Vulkan runs use the Nido sidecar (built from that source with MSVC); CUDA runs use the official CUDA 13.5 build.
- CPU runs use `-ngl 0 --device none`. `-ngl 0` alone is not a pure CPU run: the Vulkan device stays visible and still holds a compute buffer on the GPU, and decoding was 16 to 27% slower in series 1 and 2.

| Series | Tokens per run | Measured runs per configuration, after one warm-up |
| --- | --- | --- |
| 1 | 128 | 3 |
| 2 | 128 | 4 |
| 3 | GPU 512, 14B partial 256, CPU 128 | 3 on GPU, 2 on CPU and 14B |

### Results

Speeds are generation tokens/s, as ranges over the measured runs (warm-ups excluded). Gap is (estimated - measured) / measured; positive means the estimate is too high. "Unknown bandwidth" means no estimate is made. RAM is DDR5-5600 (89.6 GB/s) in every row. Gaps are computed from unrounded values (token counts and times in the server logs) and exact file sizes, so recomputing them from the rounded figures shown can differ by a point.

| Model and quant | Backend | GPU | Series, GPU power state | Measured | Estimated | Gap | Gap with the former 0.65 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 4B Q4_K_M | CPU | not used | 1 | 20.5 to 20.8 | 22.2 | +7 to +9% | +12 to +14% |
| 4B Q4_K_M | CPU | not used | 2 | 19.3 to 19.5 | 22.2 | +14 to +16% | +19 to +21% |
| 4B Q4_K_M | CPU | not used | 3 | 20.0 | 22.2 | +11% | +17% |
| 8B Q4_K_M | CPU | not used | 2 | 11.8 to 12.0 | 11.0 | -8 to -6% | -4 to -2% |
| 8B Q4_K_M | CPU | not used | 3 | 12.1 to 12.2 | 11.0 | -10 to -9% | -5% |
| 14B Q4_K_M | CPU | not used | 1 | 6.8 to 6.9 | 6.2 | -10 to -9% | -6 to -5% |
| 14B Q4_K_M | CPU | not used | 3 | 6.9 to 7.0 | 6.2 | -11% | -7% |
| 4B Q4_K_M | Vulkan | RTX 5070 Laptop | 2 and 3, low | 81.5 to 85.6 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 4B Q4_K_M | Vulkan | RTX 5070 Laptop | 3, full | 113.7 to 114.0 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 4B Q4_K_M | CUDA | RTX 5070 Laptop | 2, intermediate | 92.8 to 93.8 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 4B Q4_K_M | CUDA | RTX 5070 Laptop | 2 and 3, full | 115.1 to 117.4 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 8B Q4_K_M | Vulkan | RTX 5070 Laptop | 2, low | 48.6 to 50.1 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 8B Q4_K_M | Vulkan | RTX 5070 Laptop | 2 and 3, full | 68.6 to 69.2 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 8B Q4_K_M | CUDA | RTX 5070 Laptop | 2, low | 52.2 to 52.3 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 8B Q4_K_M | CUDA | RTX 5070 Laptop | 3, full | 70.6 to 70.8 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 4B Q4_K_M | Vulkan | RTX 5070 Laptop | 1, not recorded | 84.8 to 94.6 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 4B Q4_K_M | CUDA | RTX 5070 Laptop | 1, not recorded | 82.3 to 94.5 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 14B Q4_K_M, 26/41 layers (control) | Vulkan | RTX 5070 Laptop | 1 (not recorded) and 3 (mostly low) | 11.0 to 11.4 | unknown bandwidth | unknown bandwidth | unknown bandwidth |
| 14B Q4_K_M, 26/41 layers (control) | CUDA | RTX 5070 Laptop | 1 (not recorded) and 3 (mostly low) | 14.6 to 15.0 | unknown bandwidth | unknown bandwidth | unknown bandwidth |

Every CPU series mean is within ±15% of the estimate; the largest single-run gap is +16% (4B, series 2). The gap changes with model size, so one coefficient cannot centre all three. The CPU warm-up of 8B in series 3 (11.07 tokens/s) is slower than its measured runs. In series 1, the lowest run of some GPU configurations is reconstructed from the recorded mean because the server log lost its last request. In series 2, the 4B CPU log also stops during the fourth run, so its range and gap cover the three logged runs.

Outside the benchmark series, one 2038-token generation in the Nido app with the 14B partial offload (Vulkan) ran at 9.0 tokens/s, below the benchmark range.

Loading all 41 layers of the 14B model does not fit in 8 GB: Vulkan failed to allocate, and CUDA loaded but ran at about 2.25 tokens/s (series 1). It is excluded above.

### GPU power states

The GPU did not stay in one state, so a single speed per configuration would be misleading.

| State | Memory clock | Board power |
| --- | --- | --- |
| Full | 12201 MHz | about 100 to 115 W |
| Intermediate (series 2) | 12201 MHz, core near 1515 MHz | about 43 to 58 W |
| Low | 9001 MHz | about 45 W |

The low state is not limited to short or light loads: in the app, a continuous 4B generation stayed in it for about 20 seconds before power rose. The cause is unknown. In the low state the driver reported only the "Reliability" clock event reason, neither a power cap nor a thermal slowdown (in the full state it often reported one of those two). The 14B partial offload stayed mostly in the low state in series 3. States come from clock samples taken every 0.5 seconds, so values near a transition are approximate, and series 1 has no clock log.
