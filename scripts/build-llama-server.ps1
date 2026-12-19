# Build the pinned llama.cpp server for Windows x64 with the Vulkan backend.
# Requires Git, CMake, Visual Studio C++ build tools and the Vulkan SDK.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$tag = (Get-Content (Join-Path $root 'llama.cpp.version') -Raw).Trim()
$work = if ($env:NIDO_LLAMA_WORKDIR) { $env:NIDO_LLAMA_WORKDIR } else { Join-Path $root 'target/llama.cpp' }
$out = Join-Path $root 'src-tauri/binaries/llama-server-x86_64-pc-windows-msvc.exe'
if (-not $env:VULKAN_SDK) { throw 'VULKAN_SDK must point to an installed Vulkan SDK' }
if (-not (Test-Path (Join-Path $work '.git'))) {
    New-Item -ItemType Directory -Force $work | Out-Null
    git init -q $work
    if ($LASTEXITCODE) { throw 'git init failed' }
    git -C $work remote add origin https://github.com/ggml-org/llama.cpp.git
    if ($LASTEXITCODE) { throw 'git remote add failed' }
}
git -C $work fetch -q --depth 1 origin "refs/tags/${tag}:refs/tags/${tag}"
if ($LASTEXITCODE) { throw 'git fetch failed' }
git -C $work checkout -q --force "tags/$tag"
if ($LASTEXITCODE) { throw 'git checkout failed' }
$configure = @(
    '-S', $work, '-B', "$work/build", '-A', 'x64'
    "-DCMAKE_PREFIX_PATH=$env:VULKAN_SDK"
    '-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded'
    '-DBUILD_SHARED_LIBS=OFF'
    '-DGGML_VULKAN=ON'
    '-DGGML_NATIVE=OFF'
    '-DGGML_OPENMP=OFF' # Avoid a dependency on the MSVC OpenMP runtime DLL.
    '-DLLAMA_OPENSSL=OFF'
    '-DLLAMA_BUILD_TESTS=OFF'
    '-DLLAMA_BUILD_EXAMPLES=OFF'
    '-DLLAMA_BUILD_SERVER=ON'
)
cmake @configure
if ($LASTEXITCODE) { throw 'cmake configuration failed' }
cmake --build "$work/build" --config Release --target llama-server --parallel
if ($LASTEXITCODE) { throw 'llama-server build failed' }
New-Item -ItemType Directory -Force (Split-Path $out) | Out-Null
Copy-Item "$work/build/bin/Release/llama-server.exe" $out
& $out --version
if ($LASTEXITCODE) { throw 'llama-server version check failed' }
