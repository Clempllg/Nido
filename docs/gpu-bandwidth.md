# GPU and system RAM bandwidth

The table in `crates/nido-core/src/hardware/gpu_bandwidth.rs` lists nominal, decimal
GB/s for desktop GPUs. These are peak memory bandwidths, not measured inference
throughput. The selected dedicated GPU is the device with the largest reported VRAM,
matching the estimator's memory budget. Unknown models return no bandwidth. Exact
model matching deliberately excludes laptop, Ti, SUPER and other variants unless
listed separately. Manufacturer prefixes, case and an optional `Graphics` suffix are
normalized. Values can differ for vendor-overclocked cards.

| Model | GB/s | Manufacturer source |
| --- | ---: | --- |
| GeForce RTX 5090 | 1792 | [NVIDIA](https://www.nvidia.com/en-us/geforce/graphics-cards/compare/?section=compare-16) |
| GeForce RTX 5080 | 960 | [NVIDIA](https://www.nvidia.com/en-us/geforce/graphics-cards/compare/?section=compare-16) |
| GeForce RTX 4090 | 1008 | [NVIDIA Ada whitepaper, appendix A](https://images.nvidia.com/aem-dam/Solutions/Data-Center/l4/nvidia-ada-gpu-architecture-whitepaper-V2.02.pdf) |
| GeForce RTX 3090 Ti | 1008 | [NVIDIA Ada whitepaper, table 1](https://images.nvidia.com/aem-dam/Solutions/Data-Center/l4/nvidia-ada-gpu-architecture-whitepaper-V2.02.pdf) |
| GeForce RTX 4070 Ti SUPER | 672 | [NVIDIA](https://nvidianews.nvidia.com/news/geforce-rtx-40-super-series) |
| GeForce RTX 3090 | 936 | [NVIDIA Ampere whitepaper](https://www.nvidia.com/content/PDF/nvidia-ampere-ga-102-gpu-architecture-whitepaper-v2.pdf) |
| Radeon RX 9070 XT | 640 | [AMD](https://www.amd.com/en/products/graphics/desktops/radeon/9000-series/amd-radeon-rx-9070XT.html) |
| Radeon RX 7900 XTX | 960 | [AMD](https://www.amd.com/en/products/graphics/desktops/radeon/7000-series/amd-radeon-rx-7900xtx.html) |
| Radeon RX 7900 XT | 800 | [AMD](https://www.amd.com/en/products/graphics/desktops/radeon/7000-series/amd-radeon-rx-7900xt.html) |
| Radeon RX 7800 XT | 624 | [AMD](https://www.amd.com/en/products/graphics/desktops/radeon/7000-series/amd-radeon-rx-7800-xt.html) |
| Intel Arc B580 | 456 | [Intel](https://www.intel.com/content/www/us/en/products/sku/241598/intel-arc-b580-graphics/specifications.html) |
| Intel Arc A750 | 512 | [Intel](https://www.intel.com/content/www/us/en/ark/products/series/227960/intel-arc-dedicated-graphics-family.html) |
| Intel Arc A580 | 512 | [Intel](https://www.intel.com/content/www/us/en/products/sku/227961/intel-arc-a580-graphics/specifications.html) |

To add a GPU, verify that its name uniquely identifies the desktop memory configuration,
add one normalized-name/value pair to `GPUS`, add its manufacturer source here, and test
both the model and any easily confused variant. Do not equate cache-adjusted effective
bandwidth with physical memory bandwidth.

`bandwidth_from_transfer_rate` converts bus width in bits and effective memory data rate in
MT/s to decimal GB/s. A physical clock in MHz requires the driver's documented transfers per
cycle. The [pinned Windows device listing](llama-server-devices.md) and the Vulkan properties
currently in use do not supply both inputs. Unknown discrete GPUs therefore report unknown bandwidth.

## Windows system RAM

Nido computes system RAM bandwidth from the Windows firmware inventory
(`Win32_PhysicalMemory`): configured DIMM speed x 8 bytes x populated channels. The result is a
theoretical peak, like the table above. It is unknown when the modules report different or
missing speeds, or when their channels cannot be identified.

The value supplies the estimate for the system-memory tier, including CPU-only profiles and
integrated graphics that use system RAM. Shared-memory GPUs have no fixed VRAM bandwidth by GPU
name. Apple unified memory continues to use its chip table.
