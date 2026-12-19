# Model estimates

For unified memory and CPU-only systems, estimates use the existing single-pool memory and speed rules. For a discrete GPU, the budget is usable system RAM plus dedicated VRAM. Live estimates use available system RAM (including memory released by the currently loaded model), capped at physical RAM; VRAM uses its reported capacity.

The estimator reserves KV cache and runtime overhead in VRAM first, spilling any excess to system RAM. It divides weights evenly among the model's transformer layers and fits as many whole layers as the remaining VRAM permits. This is an approximation: actual layer sizes, runtime allocations, and VRAM availability can differ. This estimate does not configure the runtime's GPU layer count.

Decode speed uses the sum of the GPU and CPU weight read times, with the same 0.65 efficiency factor as the single-pool estimate. If a tier holding weights has an unknown or invalid bandwidth, speed is unknown. A tier with no weights does not require a bandwidth. Current hardware profiles have no separate CPU bandwidth for discrete machines, so partial-offload speeds are unknown until that information is available.

Discrete ratings apply the existing total-memory and speed thresholds: Good requires at most 70% of the combined budget and at least 20 tokens/s; Fair requires at most 90% and at least 8 tokens/s; otherwise a fitting model is Poor. Good additionally requires all layers in VRAM; partial offload can be at most Fair. A model is Won't fit if its allocation exceeds either tier's capacity, including layer granularity. When speed is unknown, the memory and full-offload conditions alone determine the rating. Variant selection continues to prefer the highest-quality Good variant, then the highest-quality Fair variant.
