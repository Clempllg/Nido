# Discrete GPU memory bandwidth

The table in `crates/nido-core/src/hardware/gpu_bandwidth.rs` lists nominal, decimal
GB/s for desktop GPUs. These are peak memory bandwidths, not measured inference
throughput. The selected dedicated GPU is the device with the largest reported VRAM,
matching the estimator's memory budget. Unknown models return no bandwidth. Exact
model matching deliberately excludes laptop, Ti, SUPER and other variants unless
listed separately. Manufacturer prefixes, case and an optional `Graphics` suffix are
normalized. Values can differ for vendor-overclocked cards.

| Model | GB/s | Manufacturer source |
| --- | ---: | --- |
| GeForce RTX 4090 | 1008 | [NVIDIA Ada whitepaper, appendix A](https://images.nvidia.com/aem-dam/Solutions/Data-Center/l4/nvidia-ada-gpu-architecture-whitepaper-V2.02.pdf) |
| GeForce RTX 3090 Ti | 1008 | [NVIDIA Ada whitepaper, table 1](https://images.nvidia.com/aem-dam/Solutions/Data-Center/l4/nvidia-ada-gpu-architecture-whitepaper-V2.02.pdf) |
| GeForce RTX 4070 Ti SUPER | 672 | [NVIDIA](https://nvidianews.nvidia.com/news/geforce-rtx-40-super-series) |
| GeForce RTX 3090 | 936 | [NVIDIA Ampere whitepaper](https://www.nvidia.com/content/PDF/nvidia-ampere-ga-102-gpu-architecture-whitepaper-v2.pdf) |
| Radeon RX 7900 XTX | 960 | [AMD](https://www.amd.com/en/products/graphics/desktops/radeon/7000-series/amd-radeon-rx-7900xtx.html) |
| Radeon RX 7900 XT | 800 | [AMD](https://www.amd.com/en/products/graphics/desktops/radeon/7000-series/amd-radeon-rx-7900xt.html) |
| Radeon RX 7800 XT | 624 | [AMD](https://www.amd.com/en/products/graphics/desktops/radeon/7000-series/amd-radeon-rx-7800-xt.html) |
| Intel Arc A750 | 512 | [Intel](https://www.intel.com/content/www/us/en/ark/products/series/227960/intel-arc-dedicated-graphics-family.html) |
| Intel Arc A580 | 512 | [Intel](https://www.intel.com/content/www/us/en/products/sku/227961/intel-arc-a580-graphics/specifications.html) |

To add a GPU, verify that its name uniquely identifies the desktop memory configuration,
add one normalized-name/value pair to `GPUS`, add its manufacturer source here, and test
both the model and any easily confused variant. Do not equate cache-adjusted effective
bandwidth with physical memory bandwidth.

`bandwidth_from_transfer_rate` calculates decimal GB/s from bus width in bits and an
**effective** memory rate in MT/s. A physical clock in MHz is not an effective rate;
it must first be multiplied by the correct transfers per cycle. For system RAM, pass
the aggregate data bus width across active channels (normally 64 bits per channel,
excluding ECC). The current Windows sidecar and Vulkan device properties do not expose
these rates or active RAM channels, so the detector does not invent a fallback. CPU-only
Windows bandwidth remains unknown. Apple unified memory continues to use its chip table.
