# Exercise the installed sidecar with a small, pinned GGUF model on the CPU.
$ErrorActionPreference = 'Stop'
$installer = Get-ChildItem 'target/release/bundle/nsis/*.exe' | Select-Object -First 1
if (-not $installer) { throw 'NSIS installer was not produced' }
$installDir = Join-Path $env:RUNNER_TEMP 'nido-smoke-install'
$install = Start-Process $installer.FullName -ArgumentList '/S', "/D=$installDir" -Wait -PassThru
if ($install.ExitCode -ne 0) { throw "Installer failed: $($install.ExitCode)" }
$server = Join-Path $installDir 'llama-server.exe'
if (-not (Test-Path $server)) { throw "Installed sidecar missing: $server" }
$model = Join-Path $env:RUNNER_TEMP 'stories260K.gguf'
Invoke-WebRequest 'https://huggingface.co/ggml-org/models/resolve/499bc8821c6b12b4e53c5bffcb21ec206f212d81/tinyllamas/stories260K.gguf' -OutFile $model
if ((Get-FileHash $model -Algorithm SHA256).Hash -ne '270cba1bd5109f42d03350f60406024560464db173c0e387d91f0426d3bd256d') { throw 'Model checksum mismatch' }
# Remove the SDK from PATH so the executable must use installed/system dependencies.
$env:PATH = (($env:PATH -split ';') | Where-Object { $_ -notlike "*$env:VULKAN_SDK*" }) -join ';'
$process = Start-Process $server -ArgumentList '-m', $model, '--host', '127.0.0.1', '--port', '18976', '-ngl', '0', '-c', '256' -PassThru -RedirectStandardOutput "$env:RUNNER_TEMP/llama-out.log" -RedirectStandardError "$env:RUNNER_TEMP/llama-err.log"
try {
    $ready = $false
    for ($i = 0; $i -lt 60; $i++) {
        if ($process.HasExited) { throw "Sidecar exited with code $($process.ExitCode)" }
        try {
            $health = Invoke-RestMethod 'http://127.0.0.1:18976/health' -TimeoutSec 2
            if ($health.status -eq 'ok') { $ready = $true; break }
        } catch { Start-Sleep -Seconds 1 }
    }
    if (-not $ready) { throw 'Sidecar did not become ready in 60 seconds' }
    $body = @{ prompt = 'Once upon a time'; n_predict = 8; temperature = 0 } | ConvertTo-Json
    $response = Invoke-RestMethod 'http://127.0.0.1:18976/completion' -Method Post -ContentType 'application/json' -Body $body -TimeoutSec 30
    if (-not $response.content) { throw 'Sidecar returned an empty completion' }
} finally {
    if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force }
    Get-Content "$env:RUNNER_TEMP/llama-err.log" -ErrorAction SilentlyContinue
}
