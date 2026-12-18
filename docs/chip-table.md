# Chip table: memory bandwidth sources

Values used by `nido-core/src/hardware/chip_table.rs` (unified memory bandwidth, GB/s).
To add a chip: add a row here with a source, then a match arm and a test in `chip_table.rs`.

| Chip | GB/s | Status | Source |
|---|---|---|---|
| M1 | 68 | Initial value, not independently re-verified | Apple M1 newsroom / tech specs |
| M1 Pro | 200 | Initial value, not independently re-verified | Apple tech specs |
| M1 Max | 400 | Initial value, not independently re-verified | Apple tech specs |
| M1 Ultra | 800 | Initial value, not independently re-verified | Apple tech specs |
| M2 | 100 | Initial value, not independently re-verified | Apple tech specs |
| M2 Pro | 200 | Initial value, not independently re-verified | Apple tech specs |
| M2 Max | 400 | Initial value, not independently re-verified | Apple tech specs |
| M2 Ultra | 800 | Initial value, not independently re-verified | Apple tech specs |
| M3 | 100 | Initial value, not independently re-verified | Apple tech specs |
| M3 Pro | 150 | Initial value, not independently re-verified | Apple tech specs |
| M3 Max | 300 (GPU cores <= 30) / 400 | Initial value, not independently re-verified | Apple tech specs |
| M3 Ultra | 819 | Initial value, not independently re-verified | Apple tech specs |
| M4 | 120 | Initial value, not independently re-verified | Apple tech specs |
| M4 Pro | 273 | Initial value, not independently re-verified | Apple tech specs |
| M4 Max | 410 (GPU cores <= 32) / 546 | Initial value, not independently re-verified | Apple tech specs |
| M5 | 153 | Initial value, not independently re-verified | Apple tech specs |
| M5 Pro | 307 | Verified 2026-12-18 | https://www.apple.com/newsroom/2026/03/apple-introduces-macbook-pro-with-all-new-m5-pro-and-m5-max/ ("up to 307GB/s") |
| M5 Max | 614 (40-core GPU only) | Verified 2026-12-18 for the top bin | Same page ("up to 614GB/s"). The lower GPU bin is intentionally unknown (`None`). |

Binned chips look up by GPU core count (`system_profiler SPDisplaysDataType` `sppci_cores`);
when the core count is unknown the bandwidth is `None` and ratings use memory only.
Verified on the development machine: `Apple M5 Pro` (16 GPU cores) -> 307 GB/s.
