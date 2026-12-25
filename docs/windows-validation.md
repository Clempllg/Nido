# Validating Nido on a real Windows PC

`scripts/windows-validate.ps1` collects, in one run, the evidence that the Windows support
work items still need from physical hardware:

| Issue | What the script records |
| --- | --- |
| #45 | `llama-server --version`, `--help` and `--list-devices`: stdout, stderr and exit code, named like the existing fixtures in `crates/nido-core/tests/fixtures/llama-server/` |
| #46 | `nido-cli hardware` next to the raw inventory it must match (CPU, RAM, video controllers, `nvidia-smi`, `vulkaninfo`) |
| #47 | The latest WinSAT formal assessment if one exists, otherwise the XML of `winsat mem` from an elevated run; DIMM rated and configured speed, module and slot count |
| #49 | The layers `llama-server` really offloads for `-ngl 0`, `auto` and `all`, read from its own log |
| #51 | Prompt and generation tokens/s per configuration, per model and per backend (Vulkan and, optionally, CUDA) |
| #52 | Proof that the sidecar loads a model and offloads it to the GPU |

## Run it

From the repository root, in Windows PowerShell 5.1 or PowerShell 7:

```powershell
# Minimum: captures and hardware (no model needed)
.\scripts\windows-validate.ps1

# Full run: benchmark a small model, and a larger one to see partial offload
.\scripts\windows-validate.ps1 `
  -Model C:\models\small-q4_k_m.gguf `
  -LargeModel C:\models\larger-than-vram-q4_k_m.gguf `
  -CudaLlamaServer C:\cuda\llama-server.exe `
  -Anonymize
```

It uses `-LlamaServer` when given; otherwise it looks for `llama-server.exe` in
`$env:NIDO_LLAMA_SERVER`, `src-tauri\binaries\` and the installed Nido app, in that order. An
explicit `-LlamaServer` or `-NidoCli` that does not exist is reported as a problem and the steps
that need it are skipped. It warns when the binary is not
the pinned build (`b13263`, commit `0c3b205`). It uses `target\release\nido-cli.exe` when present
and falls back to `cargo run -p nido-cli -- hardware`. `-OutDir` must be empty or not exist yet.
The benchmark reports an error if `-Port` (default 18080) is already in use.

Run it once from a normal prompt. Run it again from an elevated prompt if no WinSAT formal
assessment exists: the script then runs `winsat mem -xml` and saves the XML in `fixtures/`.

## What to send back

The script writes a folder and a `.zip` next to it. `REPORT.md` is the entry point: it lists the
problems it found, the `--list-devices` output, the `nido-cli hardware` output and the benchmark
table. `fixtures/` holds the raw captures. Review them and rename them after the machine's
hardware (`windows-local-*` is a placeholder) before committing any under
`crates/nido-core/tests/fixtures/llama-server/`.

The folder contains the computer name, the user name in paths and hardware identifiers.
`-Anonymize` masks the computer name, the user name and profile path, GPU UUIDs, serial numbers,
PDI, board ID and part number, PNP instance IDs, Vulkan device and driver UUIDs and the
`nvidia-smi` process list. It only recognises these, so **read every file by hand before
publishing it**. What may remain includes model names, custom paths outside your user profile,
the machine's manufacturer and model, and hardware and driver details. Nothing is uploaded.

## Limits

- It does not replace the manual checks: confirm in Task Manager that the GPU is busy while the
  app generates (#52), and that the detected values match the Performance tab (#46).
- Only flags verified against the pinned `llama-server --help` are used.
- Nido sends `-ngl all` or a layer count computed from its estimate; `-ngl auto` is only the
  fallback when it cannot estimate. `-ngl 0` offloads no layer but still reserves a compute buffer
  on the GPU, so the `cpu` rows add `--device none` for a pure CPU baseline.
- The app also passes `-t <physical cores>` (unless a thread count is set); the benchmark does not
  and leaves the thread count to `llama-server`.
- Throughput numbers are only comparable between runs on the same machine with the same model.
