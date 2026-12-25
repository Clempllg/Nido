<#
.SYNOPSIS
  Collects everything needed to validate Nido on a real Windows PC in one run.

.DESCRIPTION
  Covers the hardware-validation work items of the Windows support epic (#39):
    #45  llama-server --version / --help / --list-devices captures (stdout, stderr, exit code)
    #46  `nido-cli hardware` output next to the raw OS / GPU inventory it must match
    #47  WinSAT memory report, installed DIMM speed and channel inventory, GPU names as reported
    #49  the layers llama-server really offloads for `-ngl auto`, `all` and `0`
    #51  prompt and generation speed per configuration (CPU, auto, all) and per backend
    #52  evidence that the installed sidecar loads a model and offloads to the GPU

  Everything is written to one folder (and a .zip next to it). Read it before sharing: it contains
  the machine name, the user name inside paths, and hardware identifiers. -Anonymize masks the
  known ones, but it cannot recognise everything: read the output by hand before publishing it.
  Nothing is sent anywhere.

  Windows PowerShell 5.1 and PowerShell 7 are both supported. Only flags verified against
  `llama-server --help` of the pinned build (b13263) are used.

.PARAMETER LlamaServer
  Vulkan (or default) llama-server.exe. Default: $env:NIDO_LLAMA_SERVER, then
  src-tauri\binaries\llama-server-x86_64-pc-windows-msvc.exe, then the installed Nido app.

.PARAMETER CudaLlamaServer
  Optional second llama-server.exe built with CUDA; benchmarked as a separate backend.

.PARAMETER Model
  A small GGUF model for the benchmark (for example a 1-4B Q4_K_M). Without it the benchmark is
  skipped. Use -LargeModel too, to see partial offload on 8 GB of VRAM.

.PARAMETER LargeModel
  Optional GGUF larger than the VRAM, to exercise partial offload.

.PARAMETER NidoCli
  Path to nido-cli.exe. Default: target\release or target\debug, otherwise `cargo run`.

.PARAMETER OutDir
  Output folder, which must be empty or not exist yet. Default: .\nido-validation-<timestamp>

.PARAMETER Tokens
  Tokens generated per benchmark run (default 128).

.PARAMETER Runs
  Measured runs per configuration after one warm-up (default 3).

.PARAMETER Anonymize
  In every collected text file, mask the computer name, the user name and profile path, GPU UUIDs,
  serial numbers, PDI, board ID and part number, PNP instance IDs, Vulkan device and driver UUIDs
  and the nvidia-smi process list. Model names and paths outside the user profile are kept.

.EXAMPLE
  .\scripts\windows-validate.ps1 -Model C:\models\qwen2.5-3b-instruct-q4_k_m.gguf

.EXAMPLE
  .\scripts\windows-validate.ps1 -Model C:\m\small.gguf -LargeModel C:\m\big.gguf `
      -CudaLlamaServer C:\cuda\llama-server.exe -Anonymize
#>
[CmdletBinding()]
param(
  [string]$LlamaServer,
  [string]$CudaLlamaServer,
  [string]$Model,
  [string]$LargeModel,
  [string]$NidoCli,
  [string]$OutDir,
  [int]$Tokens = 128,
  [int]$Runs = 3,
  [int]$Port = 18080,
  [int]$LoadTimeoutSec = 180,
  [switch]$SkipBench,
  [switch]$SkipCli,
  [switch]$Anonymize
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Continue'
$PinnedTag = 'b13263'
$RepoRoot = Split-Path -Parent $PSScriptRoot
$Stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$FixtureTag = 'windows-local'   # no host name: fixtures and archives may be published
if (-not $OutDir) { $OutDir = "nido-validation-$Stamp" }
# .NET calls resolve relative paths against the process directory, not the PowerShell location.
$OutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir).TrimEnd('\', '/')
if ((Test-Path -LiteralPath $OutDir) -and
    (-not (Test-Path -LiteralPath $OutDir -PathType Container) -or (Get-ChildItem -LiteralPath $OutDir -Force | Select-Object -First 1))) {
  throw "-OutDir must be an empty or new folder: $OutDir"
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$Fixtures = Join-Path $OutDir 'fixtures'
New-Item -ItemType Directory -Force -Path $Fixtures | Out-Null
$Summary = New-Object System.Collections.Generic.List[string]
$Problems = New-Object System.Collections.Generic.List[string]

function Say([string]$Message) { Write-Host $Message }
function Note([string]$Line) { $Summary.Add($Line) }
function Problem([string]$Line) {
  $Line = $Line -replace '\s*[\r\n]+\s*', ' '
  $Problems.Add($Line); Write-Warning $Line
}

# Start-Process joins -ArgumentList with spaces and quotes nothing.
function Format-Argument([string]$Value) {
  if ($Value -and $Value -notmatch '[\s"]') { return $Value }
  return '"' + (($Value -replace '(\\*)"', '$1$1\"') -replace '(\\+)$', '$1$1') + '"'
}

function Test-Capture([string]$What, $Result) {
  if ($Result.TimedOut) { Problem "$What timed out after $($Result.Seconds)s." }
  elseif ($Result.ExitCode -ne 0) { Problem "$What failed (exit $($Result.ExitCode))." }
}

function Format-Cell($Value) { return (("$Value" -replace '\s*[\r\n]+\s*', ' ') -replace '\|', '\|') }

# Masks identifiers in one file's text.
function Hide-Identifiers([string]$Text) {
  if ($env:USERPROFILE) {
    # Plain, forward-slash and JSON-escaped spellings of the profile folder.
    $pattern = (($env:USERPROFILE -split '\\') | ForEach-Object { [regex]::Escape($_) }) -join '(?:\\{1,2}|/)'
    $Text = [regex]::Replace($Text, $pattern, '%USERPROFILE%', 'IgnoreCase')
  }
  # nvidia-smi -q: the process list shows what else was running.
  $Text = [regex]::Replace($Text, '(?m)^([ \t]*)Processes[ \t]*\r?\n(?:(?:\1[ \t]+[^\r\n]*)?\r?\n)*', ('$1Processes: REDACTED' + "`n"))
  $fields = 'Serial Number|Chassis Serial Number|GPU UUID|GPU PDI|Board ID|Board Part Number|FRU Part Number|GPU Fabric GUID|ClusterUUID|deviceUUID|driverUUID'
  $Text = [regex]::Replace($Text, "(?m)^([ \t]*(?:$fields)[ \t]*[:=][ \t]*)(?!N/A)[^\s][^\r\n]*", '$1REDACTED')
  $Text = [regex]::Replace($Text, '(GPU|MIG)-[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}', '$1-REDACTED', 'IgnoreCase')
  # PNP device IDs: keep the enumerator and hardware ID, mask the instance suffix.
  $Text = [regex]::Replace($Text, '\b((?:PCI|USB|ACPI|HDAUDIO|SCSI|DISPLAY|HID|STORAGE|SWD)\\[^\\\s|"<]+\\)[^\s|"<,]+', '$1REDACTED', 'IgnoreCase')
  $Text = [regex]::Replace($Text, '(<([\w.]*(?:Serial|UUID)[\w.]*)(?:\s[^<>]*)?>)[^<]+(</\2>)', '$1REDACTED$3', 'IgnoreCase')
  foreach ($pair in @(@($env:COMPUTERNAME, 'HOST'), @([System.Net.Dns]::GetHostName(), 'HOST'), @($env:USERNAME, 'USER'))) {
    if ($pair[0]) { $Text = [regex]::Replace($Text, [regex]::Escape($pair[0]), $pair[1], 'IgnoreCase') }
  }
  return $Text
}

function Save-Text([string]$Name, $Content, [string]$Dir = $OutDir) {
  $path = Join-Path $Dir $Name
  # UTF-8 without BOM, LF line endings, no trailing whitespace: fixture friendly.
  $text = (($Content | Out-String) -replace "`r`n", "`n").TrimEnd() -split "`n" |
    ForEach-Object { $_.TrimEnd() }
  [System.IO.File]::WriteAllText($path, (($text -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding($false)))
  return $path
}

function Find-LlamaServer {
  # An explicit path is used or nothing is: no silent fallback to another binary.
  if ($LlamaServer) {
    if (Test-Path -LiteralPath $LlamaServer -PathType Leaf) { return (Resolve-Path -LiteralPath $LlamaServer).ProviderPath }
    return $null
  }
  $candidates = @()
  if ($env:NIDO_LLAMA_SERVER) { $candidates += $env:NIDO_LLAMA_SERVER }
  $candidates += (Join-Path $RepoRoot 'src-tauri\binaries\llama-server-x86_64-pc-windows-msvc.exe')
  foreach ($root in @($env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:LOCALAPPDATA)) {
    if ($root) {
      $candidates += (Join-Path $root 'Nido\llama-server.exe')
      $candidates += (Join-Path $root 'Programs\Nido\llama-server.exe')
    }
  }
  foreach ($c in $candidates) { if ($c -and (Test-Path -LiteralPath $c)) { return (Resolve-Path -LiteralPath $c).Path } }
  return $null
}

# Runs a program, captures stdout / stderr / exit code separately, with a timeout.
function Invoke-Captured([string]$Exe, [string[]]$Arguments, [int]$TimeoutSec = 60) {
  $out = [System.IO.Path]::GetTempFileName()
  $err = [System.IO.Path]::GetTempFileName()
  $result = [ordered]@{ ExitCode = $null; TimedOut = $false; Stdout = ''; Stderr = ''; Seconds = 0 }
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  try {
    $splat = @{ FilePath = $Exe; NoNewWindow = $true; PassThru = $true
                RedirectStandardOutput = $out; RedirectStandardError = $err }
    if ($Arguments -and $Arguments.Count -gt 0) { $splat.ArgumentList = @($Arguments | ForEach-Object { Format-Argument $_ }) }
    $p = Start-Process @splat
    $null = $p.Handle   # Windows PowerShell 5.1: without this, ExitCode is $null after -PassThru
    if (-not $p.WaitForExit($TimeoutSec * 1000)) {
      $result.TimedOut = $true
      try { $p.Kill() } catch { }
    } else { $p.WaitForExit(); $result.ExitCode = $p.ExitCode }
  } catch {
    $result.Stderr = "failed to start: $($_.Exception.Message)"
  }
  $sw.Stop(); $result.Seconds = [math]::Round($sw.Elapsed.TotalSeconds, 1)
  if (Test-Path $out) { $result.Stdout = [System.IO.File]::ReadAllText($out) }
  if (Test-Path $err) { $result.Stderr += [System.IO.File]::ReadAllText($err) }
  Remove-Item $out, $err -ErrorAction SilentlyContinue
  return [pscustomobject]$result
}

function Test-Admin {
  try {
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    return (New-Object Security.Principal.WindowsPrincipal($id)).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
  } catch { return $false }
}

# ---------------------------------------------------------------------------------------------
Say '== 1/7 System inventory (what Nido detection must match)'
$sys = New-Object System.Collections.Generic.List[string]
try {
  $os = Get-CimInstance Win32_OperatingSystem
  $cs = Get-CimInstance Win32_ComputerSystem
  $sys.Add("OS: $($os.Caption) $($os.Version) build $($os.BuildNumber) ($($os.OSArchitecture))")
  $sys.Add("Machine: $($cs.Manufacturer) $($cs.Model)")
  $sys.Add("Installed RAM (bytes): $($cs.TotalPhysicalMemory)  = $([math]::Round($cs.TotalPhysicalMemory/1GB,2)) GiB")
  $sys.Add("Free RAM now (KiB): $($os.FreePhysicalMemory)")
  foreach ($cpu in Get-CimInstance Win32_Processor) {
    $sys.Add("CPU: $($cpu.Name.Trim()) | physical cores $($cpu.NumberOfCores) | logical $($cpu.NumberOfLogicalProcessors) | max MHz $($cpu.MaxClockSpeed)")
  }
  $sys.Add('')
  $sys.Add('Video controllers (Win32_VideoController; AdapterRAM is a 32-bit field and wraps above 4 GiB):')
  foreach ($gpu in Get-CimInstance Win32_VideoController) {
    $sys.Add("  - $($gpu.Name) | driver $($gpu.DriverVersion) | AdapterRAM $($gpu.AdapterRAM) | $($gpu.PNPDeviceID)")
  }
  $sys.Add('')
  $sys.Add('Memory modules (Win32_PhysicalMemory): speed = rated MT/s, configured = running MT/s')
  $dimms = @(Get-CimInstance Win32_PhysicalMemory)
  foreach ($d in $dimms) {
    $sys.Add("  - $($d.DeviceLocator) / $($d.BankLabel) | $([math]::Round($d.Capacity/1GB,0)) GiB | speed $($d.Speed) | configured $($d.ConfiguredClockSpeed) | SMBIOS type $($d.SMBIOSMemoryType) | width $($d.DataWidth)/$($d.TotalWidth) bit | $($d.Manufacturer) $($d.PartNumber)")
  }
  $sys.Add("  modules: $($dimms.Count); distinct locators: $(@($dimms | Select-Object -ExpandProperty DeviceLocator -Unique).Count)")
  foreach ($array in Get-CimInstance Win32_PhysicalMemoryArray) {
    $sys.Add("  slots (Win32_PhysicalMemoryArray.MemoryDevices): $($array.MemoryDevices)")
  }
} catch { Problem "System inventory failed: $($_.Exception.Message)" }
Save-Text 'system-inventory.txt' $sys | Out-Null

$nvsmi = Get-Command nvidia-smi -ErrorAction SilentlyContinue
if ($nvsmi) {
  $r = Invoke-Captured $nvsmi.Source @('--query-gpu=name,driver_version,memory.total,memory.free,memory.used,clocks.max.memory,clocks.max.sm,power.limit,pcie.link.gen.current,pcie.link.width.current', '--format=csv') 30
  Save-Text 'nvidia-smi-query.txt' ($r.Stdout + $r.Stderr) | Out-Null
  Test-Capture 'nvidia-smi --query-gpu' $r
  $r = Invoke-Captured $nvsmi.Source @('-q') 60
  Save-Text 'nvidia-smi-q.txt' ($r.Stdout + $r.Stderr) | Out-Null
  Test-Capture 'nvidia-smi -q' $r
} else { Note '- nvidia-smi not found (NVIDIA driver tools not on PATH).' }

$vkinfo = Get-Command vulkaninfo -ErrorAction SilentlyContinue
if ($vkinfo) {
  $r = Invoke-Captured $vkinfo.Source @('--summary') 60
  Save-Text 'vulkaninfo-summary.txt' ($r.Stdout + $r.Stderr) | Out-Null
  Test-Capture 'vulkaninfo --summary' $r
} else { Note '- vulkaninfo not found (installed with the Vulkan SDK); skipped.' }

# ---------------------------------------------------------------------------------------------
Say '== 2/7 llama-server captures (#45)'
$Server = Find-LlamaServer
if (-not $Server) {
  if ($LlamaServer) { Problem "-LlamaServer not found: $LlamaServer. Captures and benchmarks are skipped." }
  else { Problem 'llama-server.exe not found. Pass -LlamaServer, set NIDO_LLAMA_SERVER, or install Nido.' }
} else {
  Say "   using $Server"
  Note "- Vulkan/default sidecar: $Server"
  $tag = $FixtureTag
  foreach ($cap in @(@('version', '--version'), @('help', '--help'), @('list-devices', '--list-devices'))) {
    $r = Invoke-Captured $Server @($cap[1]) 60
    Save-Text "$tag-$($cap[0]).stdout.txt" $r.Stdout $Fixtures | Out-Null
    Save-Text "$tag-$($cap[0]).stderr.txt" $r.Stderr $Fixtures | Out-Null
    $code = if ($r.TimedOut) { 'TIMEOUT' } else { $r.ExitCode }
    Note "- llama-server $($cap[1]): exit $code in $($r.Seconds)s"
    Test-Capture "llama-server $($cap[1])" $r
  }
  $versionText = Get-Content (Join-Path $Fixtures "$tag-version.stdout.txt") -Raw -ErrorAction SilentlyContinue
  $versionErr = Get-Content (Join-Path $Fixtures "$tag-version.stderr.txt") -Raw -ErrorAction SilentlyContinue
  if (-not (("$versionText$versionErr") -match '0c3b205')) {
    Problem "llama-server is not the pinned $PinnedTag build (commit 0c3b205 expected). Results may not match Nido's sidecar."
  }
  $devices = Get-Content (Join-Path $Fixtures "$tag-list-devices.stdout.txt") -Raw -ErrorAction SilentlyContinue
  if (-not $devices) { $devices = '' }
  if ($devices -match '\(none\)') { Problem 'llama-server --list-devices reports (none): Vulkan loader or GPU driver missing.' }
  Note ''
  Note '--list-devices stdout:'
  Note ('```' + "`n" + ($devices.TrimEnd()) + "`n" + '```')
}
if ($CudaLlamaServer) {
  if (Test-Path -LiteralPath $CudaLlamaServer -PathType Leaf) {
    $CudaLlamaServer = (Resolve-Path -LiteralPath $CudaLlamaServer).ProviderPath
    Note "- CUDA llama-server: $CudaLlamaServer"
    foreach ($cap in @('version', 'list-devices')) {
      $r = Invoke-Captured $CudaLlamaServer @("--$cap") 60
      Save-Text "cuda-$cap.stdout.txt" $r.Stdout $Fixtures | Out-Null
      Save-Text "cuda-$cap.stderr.txt" $r.Stderr $Fixtures | Out-Null
      $code = if ($r.TimedOut) { 'TIMEOUT' } else { $r.ExitCode }
      Note "- CUDA llama-server --$($cap): exit $code in $($r.Seconds)s"
      Test-Capture "CUDA llama-server --$cap" $r
      if ($cap -eq 'version' -and -not (("$($r.Stdout)$($r.Stderr)") -match '0c3b205')) {
        Problem "The CUDA llama-server is not the pinned $PinnedTag build (commit 0c3b205 expected)."
      }
    }
  } else { Problem "-CudaLlamaServer not found: $CudaLlamaServer" }
}

# ---------------------------------------------------------------------------------------------
Say '== 3/7 nido-cli hardware (#46)'
if ($SkipCli) { Note '- nido-cli skipped (-SkipCli).' }
elseif ($LlamaServer -and -not $Server) { Note '- nido-cli hardware skipped: -LlamaServer not found, it would have used another sidecar.' }
elseif ($NidoCli -and -not (Test-Path -LiteralPath $NidoCli -PathType Leaf)) { Problem "-NidoCli not found: $NidoCli. nido-cli hardware is skipped." }
else {
  $hadServerEnv = Test-Path Env:NIDO_LLAMA_SERVER
  $previousServerEnv = $env:NIDO_LLAMA_SERVER
  try {
    if ($Server) { $env:NIDO_LLAMA_SERVER = $Server }
    $candidates = if ($NidoCli) { @($NidoCli) } else { @((Join-Path $RepoRoot 'target\release\nido-cli.exe'), (Join-Path $RepoRoot 'target\debug\nido-cli.exe')) }
    $cli = $null
    foreach ($c in $candidates) {
      if (Test-Path -LiteralPath $c) { $cli = (Resolve-Path -LiteralPath $c).ProviderPath; break }
    }
    if ($cli) {
      Note "- nido-cli used: $cli"
      $r = Invoke-Captured $cli @('hardware') 120
    } elseif (Get-Command cargo -ErrorAction SilentlyContinue) {
      Note '- nido-cli used: cargo run -p nido-cli (this checkout)'
      Push-Location $RepoRoot
      try { $r = Invoke-Captured 'cargo' @('run', '-q', '-p', 'nido-cli', '--', 'hardware') 900 } finally { Pop-Location }
    } else { $r = $null; Problem 'Neither nido-cli.exe nor cargo found; skipped `nido-cli hardware`.' }
    if ($r) {
      Save-Text 'nido-cli-hardware.stdout.txt' $r.Stdout | Out-Null
      Save-Text 'nido-cli-hardware.stderr.txt' $r.Stderr | Out-Null
      Note "- nido-cli hardware: exit $($r.ExitCode)"
      Note ('```' + "`n" + $r.Stdout.TrimEnd() + "`n" + '```')
      Test-Capture 'nido-cli hardware (see nido-cli-hardware.stderr.txt)' $r
    }
  } finally {
    if ($hadServerEnv) { $env:NIDO_LLAMA_SERVER = $previousServerEnv }
    else { Remove-Item Env:NIDO_LLAMA_SERVER -ErrorAction SilentlyContinue }
  }
}

# ---------------------------------------------------------------------------------------------
Say '== 4/7 WinSAT memory report (#47)'
$winsatDir = Join-Path $env:SystemRoot 'Performance\WinSAT\DataStore'
$formal = $null
if (Test-Path $winsatDir) {
  $formal = Get-ChildItem $winsatDir -Filter '*Formal.Assessment*.xml' -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
}
if ($formal) {
  Copy-Item $formal.FullName (Join-Path $Fixtures 'winsat-formal.assessment.xml')
  Note "- WinSAT report found: $($formal.Name) ($($formal.LastWriteTime))"
} else {
  Note '- No WinSAT formal assessment in the DataStore (common on recent Windows).'
  if (Test-Admin) {
    Say '   running winsat mem (about a minute)'
    $xml = Join-Path $Fixtures 'winsat-mem.xml'
    $r = Invoke-Captured 'winsat' @('mem', '-xml', $xml) 300
    Save-Text 'winsat-mem.stdout.txt' ($r.Stdout + $r.Stderr) | Out-Null
    Test-Capture 'winsat mem' $r
    if (Test-Path -LiteralPath $xml) { Note '- winsat mem XML saved as fixtures/winsat-mem.xml.' }
    else { Problem 'winsat mem did not write its XML report.' }
  } else {
    Note '- Run this script from an elevated prompt to save a `winsat mem` XML report.'
  }
}

# ---------------------------------------------------------------------------------------------
# Benchmark helpers
function Get-FreeVram {
  if (-not $nvsmi) { return $null }
  $r = Invoke-Captured $nvsmi.Source @('--query-gpu=memory.used,memory.total', '--format=csv,noheader,nounits') 20
  return ($r.Stdout.Trim())
}

function Invoke-ServerBench([string]$Label, [string]$Exe, [string]$ModelPath, [string]$Ngl, [string[]]$Extra = @()) {
  $stem = [IO.Path]::GetFileNameWithoutExtension($ModelPath) -replace '[^A-Za-z0-9._-]', '_'
  $name = "$Label-$stem-ngl$Ngl"
  for ($n = 2; Test-Path -LiteralPath (Join-Path $OutDir "bench-$name.server.stderr.log"); $n++) { $name = "$Label-$stem-ngl$Ngl-$n" }
  Say "   $name"
  $logOut = Join-Path $OutDir "bench-$name.server.stdout.log"
  $logErr = Join-Path $OutDir "bench-$name.server.stderr.log"
  $argList = @('-m', $ModelPath, '--host', '127.0.0.1', '--port', "$Port", '-c', '4096', '-ngl', $Ngl,
               '-fa', 'auto', '--jinja', '--no-webui', '-lv', '4')   # b13263 logs "offloaded X/Y layers" only from -lv 4
  $argList += $Extra
  $row = [ordered]@{ Config = $Label; Model = [IO.Path]::GetFileName($ModelPath); Ngl = $Ngl
                     Loaded = $false; Offload = ''; PromptTps = $null; GenTps = $null; Tokens = ''; VramUsedMiB = ''; Error = '' }
  $proc = $null
  try {
    # Otherwise /health and /completion could be answered by another server.
    $listeners = [System.Net.NetworkInformation.IPGlobalProperties]::GetIPGlobalProperties().GetActiveTcpListeners()
    if ($listeners | Where-Object { $_.Port -eq $Port }) {
      $row.Error = "port $Port is already in use (pass -Port)"; return [pscustomobject]$row
    }
    $quoted = @($argList | ForEach-Object { Format-Argument $_ })
    $proc = Start-Process -FilePath $Exe -ArgumentList $quoted -NoNewWindow -PassThru `
      -RedirectStandardOutput $logOut -RedirectStandardError $logErr
    $null = $proc.Handle   # keep the handle so ExitCode is readable on Windows PowerShell 5.1
    $deadline = (Get-Date).AddSeconds($LoadTimeoutSec)
    $ready = $false
    while ((Get-Date) -lt $deadline -and -not $proc.HasExited) {
      try {
        $h = Invoke-WebRequest -UseBasicParsing -Uri "http://127.0.0.1:$Port/health" -TimeoutSec 3
        if ($h.StatusCode -eq 200) { $ready = $true; break }
      } catch { }
      Start-Sleep -Milliseconds 700
    }
    if (-not $ready) { $row.Error = if ($proc.HasExited) { "server exited with $($proc.ExitCode)" } else { 'load timeout' }; return [pscustomobject]$row }
    if ($proc.HasExited) { $row.Error = "server exited with $($proc.ExitCode); something else answered on port $Port"; return [pscustomobject]$row }
    $row.Loaded = $true
    $log = (Get-Content $logErr -Raw -ErrorAction SilentlyContinue) + (Get-Content $logOut -Raw -ErrorAction SilentlyContinue)
    $m = [regex]::Match($log, 'offloaded\s+(\d+)/(\d+)\s+layers to GPU')
    if ($m.Success) { $row.Offload = "$($m.Groups[1].Value)/$($m.Groups[2].Value)" }
    $row.VramUsedMiB = Get-FreeVram
    $body = @{ prompt = ('Write a detailed explanation of how a transformer language model generates text. ' * 6)
               n_predict = $Tokens; temperature = 0; cache_prompt = $false; stream = $false } | ConvertTo-Json
    $prompt = @(); $gen = @(); $counts = @()
    for ($i = 0; $i -le $Runs; $i++) {   # run 0 is the warm-up and is discarded
      $resp = Invoke-RestMethod -Method Post -Uri "http://127.0.0.1:$Port/completion" -Body $body `
        -ContentType 'application/json' -TimeoutSec 600
      if ($i -gt 0 -and $resp.timings) {
        $prompt += [double]$resp.timings.prompt_per_second
        $gen += [double]$resp.timings.predicted_per_second
        $counts += [int]$resp.timings.predicted_n
      }
    }
    $row.Tokens = $counts -join ' '
    if (@($counts | Where-Object { $_ -lt $Tokens }).Count) {
      Problem "$($name): a run generated fewer tokens than the $Tokens requested ($($row.Tokens))."
    }
    if ($gen.Count) {
      $row.PromptTps = [math]::Round((($prompt | Measure-Object -Average).Average), 1)
      $row.GenTps = [math]::Round((($gen | Measure-Object -Average).Average), 1)
    }
  } catch { $row.Error = $_.Exception.Message }
  finally {
    if ($proc -and -not $proc.HasExited) { try { $proc.Kill(); $proc.WaitForExit(10000) | Out-Null } catch { } }
    Start-Sleep -Seconds 2
  }
  return [pscustomobject]$row
}

Say '== 5/7 Benchmark: load, offload and speed (#49 #51 #52)'
$bench = New-Object System.Collections.Generic.List[object]
if ($SkipBench -or -not $Model) {
  Note '- Benchmark skipped (pass -Model <small.gguf>, optionally -LargeModel and -CudaLlamaServer).'
} elseif (-not $Server) {
  Note '- Benchmark skipped: no llama-server.exe.'
} else {
  $models = @($Model); if ($LargeModel) { $models += $LargeModel }
  foreach ($mp in $models) {
    if (-not (Test-Path -LiteralPath $mp)) { Problem "Model not found: $mp"; continue }
    $mp = (Resolve-Path -LiteralPath $mp).ProviderPath
    # `-ngl 0` still reserves a compute buffer on the GPU; only `--device none` is a pure CPU baseline.
    $bench.Add((Invoke-ServerBench 'cpu' $Server $mp '0' @('--device', 'none')))
    # `0` = no layer offloaded. Nido sends `all` or a layer count from its estimate; `auto` is only the
    # fallback when it cannot estimate. The app also passes `-t <physical cores>`; this benchmark does not.
    foreach ($ngl in @('0', 'auto', 'all')) { $bench.Add((Invoke-ServerBench 'default' $Server $mp $ngl)) }
    if ($CudaLlamaServer -and (Test-Path -LiteralPath $CudaLlamaServer)) {
      foreach ($ngl in @('auto', 'all')) { $bench.Add((Invoke-ServerBench 'cuda' $CudaLlamaServer $mp $ngl)) }
    }
  }
}

foreach ($b in $bench) {
  $what = "Benchmark $($b.Config) $($b.Model) -ngl $($b.Ngl)"
  if ($b.Error) { Problem "$what failed: $($b.Error)" }
  elseif ($null -eq $b.GenTps) { Problem "$what returned no timings." }
}

# ---------------------------------------------------------------------------------------------
Say '== 6/7 Report'
$report = New-Object System.Collections.Generic.List[string]
$report.Add("# Nido Windows validation ($Stamp)")
$report.Add('')
$report.Add("Pinned llama.cpp: $PinnedTag. Script: scripts/windows-validate.ps1. Elevated: $(Test-Admin).")
$report.Add('')
$report.Add('## Problems')
if ($Problems.Count) { $Problems | ForEach-Object { $report.Add("- $_") } } else { $report.Add('- none') }
$report.Add('')
$report.Add('## Summary')
$Summary | ForEach-Object { $report.Add($_) }
if ($bench.Count) {
  $report.Add('')
  $report.Add('## Benchmark (tokens/s, mean of measured runs; first run discarded)')
  $report.Add('')
  $columns = @('Config', 'Model', 'Ngl', 'Loaded', 'Offload', 'VramUsedMiB', 'PromptTps', 'GenTps', 'Tokens', 'Error')
  $report.Add('| Backend | Model | -ngl | Loaded | Offloaded layers | VRAM used/total MiB | Prompt t/s | Gen t/s | Tokens per run | Error |')
  $report.Add('| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |')
  foreach ($b in $bench) {
    $cells = foreach ($c in $columns) { Format-Cell $b.$c }
    $report.Add('| ' + ($cells -join ' | ') + ' |')
  }
  # String interpolation is culture invariant; Export-Csv alone would write decimal commas.
  $bench | ForEach-Object {
    $row = [ordered]@{}
    foreach ($p in $_.PSObject.Properties) { $row[$p.Name] = "$($p.Value)" }
    [pscustomobject]$row
  } | Export-Csv -NoTypeInformation -Encoding UTF8 -Path (Join-Path $OutDir 'benchmark.csv')
}
$report.Add('')
$report.Add('## Checklist to tick by hand')
$report.Add('- [ ] #46: GPU names, VRAM and RAM above match Task Manager (Performance tab); the integrated GPU is not counted as dedicated VRAM.')
$report.Add('- [ ] #52: install Nido, load the small model in the app, and confirm the GPU is busy (Task Manager, GPU engine "3D"/"Compute") while generating.')
$report.Add('- [ ] #49: in the app, a model bigger than VRAM loads with a partial offload, not CPU only and not an out-of-memory error.')
Save-Text 'REPORT.md' $report | Out-Null

# ---------------------------------------------------------------------------------------------
$anonymizeFailed = $false
if ($Anonymize) {
  Say '== Anonymizing names and identifiers'
  # Every file here was created by this run: -OutDir was empty.
  foreach ($f in Get-ChildItem -LiteralPath $OutDir -Recurse -File) {
    try {
      # Keep each file's encoding (WinSAT writes UTF-16 XML); BOM-less files are UTF-8.
      $reader = New-Object System.IO.StreamReader($f.FullName, (New-Object System.Text.UTF8Encoding($false)), $true)
      try { $t = $reader.ReadToEnd(); $encoding = $reader.CurrentEncoding } finally { $reader.Dispose() }
      [System.IO.File]::WriteAllText($f.FullName, (Hide-Identifiers $t), $encoding)
    } catch {
      $anonymizeFailed = $true
      Problem "Could not anonymize $($f.Name): $($_.Exception.Message)"
    }
  }
}

Say '== 7/7 Archive'
$zip = "$OutDir.zip"
try {
  if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
  if ($anonymizeFailed) { Problem 'No zip was created because anonymization failed.' }
  else {
    Compress-Archive -LiteralPath @(Get-ChildItem -LiteralPath $OutDir | ForEach-Object { $_.FullName }) -DestinationPath $zip -Force
    Say "   $zip"
  }
} catch { Problem "Could not create the zip: $($_.Exception.Message)" }

Say ''
Say "Done. Report: $(Join-Path $OutDir 'REPORT.md')"
if ($Problems.Count) { Say "$($Problems.Count) problem(s) were recorded; see the Problems section." }
