# Local LLM Setup Log

## Date: 2026-01-24

### System State (Pre-Install)

- **GPU**: NVIDIA GeForce RTX 4080, 16376 MiB total, 2133 MiB used, 13789 MiB free
- **Ollama**: Not installed

---

## Step 1: Install Ollama

**Method**: Installed `ollama-cuda` via home-manager (NixOS/Nix)

**Initial version**: 0.11.10 (from nixpkgs 25.11 channel)

**Issue encountered**: When attempting to pull `qwen3-coder`, received error:
```
Error: pull model manifest: 412:
The model you are attempting to pull requires a newer version of Ollama.
```

**Resolution**: User upgraded to `ollama-cuda` 0.14.3 from nixpkgs unstable

**Final version**: 0.14.3

---

## Step 2: Pull Qwen3 14B

**Command**: `ollama pull qwen3:14b`

**Status**: SUCCESS

**Details**:
- Download size: 9.3 GB
- Model ID: bdbd181c33f2
- Quantization: Q4_K_M

---

## Step 3: Pull Qwen3-Coder-30B

**Command**: `ollama pull qwen3-coder:30b`

**Status**: SUCCESS

**Issues encountered**:
1. Initial attempt with tag `qwen3-coder:30b-a3b` failed — tag doesn't exist
2. Correct tag is `qwen3-coder:30b` (the MoE model with 30B total / 3.3B active params)

**Details**:
- Download size: 18 GB
- Model ID: 06c1097efce0

---

## Step 4: Verify Setup

### Issue 1: Insufficient System RAM

**Error**: `model requires more system memory (9.4 GiB) than is available (6.8 GiB)`

**Cause**: System had 117GB/125GB RAM in use (Firefox ~28GB, unison ~23GB, etc.)

**Resolution**: User closed some applications to free ~10GB RAM

### Issue 2: Ollama Not Using GPU (CUDA backend not loading)

**Symptom**: Logs showed:
```
load_backend: loaded CPU backend from .../libggml-cpu-icelake.so
offloaded 0/41 layers to GPU
```

**Root Cause**: The CUDA backend (`libggml-cuda.so`) couldn't find `libggml-base.so` because `LD_LIBRARY_PATH` wasn't set to include the Ollama lib directory.

**Investigation**:
```bash
ldd /nix/store/.../ollama-0.14.3/lib/ollama/libggml-cuda.so
# showed: libggml-base.so.0 => not found
```

**Fix Applied**: Added to home-manager config (`home-x86_64-Linux-<hostname>.nix`):
```nix
sessionVariables = common.home.sessionVariables // {
  # ... other vars ...
  LD_LIBRARY_PATH = "${pkgsUnstable.ollama-cuda}/lib/ollama\${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}";
};
```

### Issue 3: Session Variables Not Sourced in Non-Login Shells

**Symptom**: After home-manager switch, `echo $LD_LIBRARY_PATH` was empty in new bash shells.

**Root Cause**: `hm-session-vars.sh` is sourced from `.profile` (login shells only), but terminal emulators start non-login shells that only source `.bashrc`.

**Fix Applied**: Added to `home-common.nix`:
```nix
programs.bash.initExtra = ''
  # Source session vars for non-login shells (e.g., terminal emulators)
  [[ -f "$HOME/.nix-profile/etc/profile.d/hm-session-vars.sh" ]] && \
    source "$HOME/.nix-profile/etc/profile.d/hm-session-vars.sh"
'';
```

### Issue 4: Stale Guard Variable After Config Change

**Symptom**: Even after rebuild, `LD_LIBRARY_PATH` was empty.

**Root Cause**: `__HM_SESS_VARS_SOURCED=1` was exported and inherited from parent shell (set before LD_LIBRARY_PATH was added). The guard in `hm-session-vars.sh` caused early return.

**Resolution**: Run once in current session:
```bash
unset __HM_SESS_VARS_SOURCED
source ~/.nix-profile/etc/profile.d/hm-session-vars.sh
```
Or do a full logout/login.

---

## Current Status

- **Models downloaded**: qwen3:14b (9.3GB), qwen3-coder:30b (18GB)
- **Ollama version**: 0.14.3
- **CUDA backend**: Fixed (LD_LIBRARY_PATH configured)
- **Pending**: Restart shell/claude-code to verify GPU offload works

---

## Files Modified

1. `~/dotfiles/.config/home-manager/home-x86_64-Linux-<hostname>.nix`
   - Added `LD_LIBRARY_PATH` to sessionVariables

2. `~/dotfiles/.config/home-manager/home-common.nix`
   - Added `programs.bash.initExtra` to source session vars in non-login shells

---

## Date: 2026-01-25

### Issue 5: GPU Not Detected on Non-NixOS (Pop!_OS)

**Symptom**: After fixing `LD_LIBRARY_PATH`, ollama still shows:
```
msg="inference compute" id=cpu library=cpu
msg="entering low vram mode" "total vram"="0 B"
load_backend: loaded CPU backend from .../libggml-cpu-icelake.so
offloaded 0/41 layers to GPU
```

Inference speed was ~4 tokens/sec (CPU-only).

**Root Cause**: The `ollama-cuda` nix package wrapper expects `/run/opengl-driver/lib` - a NixOS-specific path that doesn't exist on Pop!_OS:
```
# From the ollama wrapper:
--suffix 'LD_LIBRARY_PATH' ':' '/run/opengl-driver/lib'
```

On Pop!_OS, the NVIDIA driver libraries are at `/lib/x86_64-linux-gnu/libcuda*` and `/lib/x86_64-linux-gnu/libnvidia*`.

**Solution**: Use [nixGL](https://github.com/nix-community/nixGL) - a wrapper tool designed to run Nix OpenGL/CUDA applications on non-NixOS systems.

### nixGL Setup - Home-Manager Integration (Implemented)

**Changes made to dotfiles:**

1. `flake.nix` - Added nixGL as flake input and passed to extraSpecialArgs:
```nix
inputs.nixgl = {
  url = "github:nix-community/nixGL";
  inputs.nixpkgs.follows = "nixpkgs";
};
# ... and in outputs:
extraSpecialArgs = { inherit nixgl; };
```

2. `linux.nix` - Centralized nixGL config for all non-NixOS Linux systems:
```nix
{ inputs, config, pkgs, nixgl ? null, ... }:
{
  packages = with pkgs; [ appimage-run ];

  # Only configure nixGL if nixgl is provided
  nixGLConfig = if nixgl != null then {
    targets.genericLinux.nixGL = {
      packages = nixgl.packages;
      defaultWrapper = "nvidia";
      installScripts = [ "nvidia" ];
    };
  } else {};
}
```

3. `home-x86_64-Linux-<hostname>.nix` - Uses linux.nix config and wraps ollama:
```nix
{ inputs, config, pkgs, nixgl, ... }:
let
  linuxCommon = import ./linux.nix { inherit inputs config pkgs nixgl; };
in {
  inherit (linuxCommon.nixGLConfig) targets;
  home.packages = [
    (config.lib.nixGL.wrap pkgsUnstable.ollama-cuda)
  ];
}
```
Note: NixOS configs don't pass nixgl, so they skip nixGL (not needed on NixOS).

4. `build.sh` - Added `--impure` flag to home-manager switch (required for nixGL)

**To apply changes:**
```bash
cd ~/dotfiles
./build.sh
```

---

## Current Status - WORKING!

- **Models downloaded**: qwen3:14b (9.3GB), qwen3-coder:30b (18GB)
- **Ollama version**: 0.14.3
- **GPU**: NVIDIA GeForce RTX 4080 (16GB VRAM) - **DETECTED**
- **CUDA backend**: Working via nixGL overlay
- **Layer offloading**: 41/41 layers on GPU

### Performance Results (qwen3:14b)

| Metric | Before (CPU) | After (GPU) | Speedup |
|--------|-------------|-------------|---------|
| eval rate | 4.23 tokens/s | 61.00 tokens/s | **14x** |
| prompt eval | 33 tokens/s | 421.75 tokens/s | **13x** |

---

## Codex CLI Integration - COMPLETE

Codex has built-in Ollama support:
```bash
codex --oss --local-provider ollama -m qwen3:14b
codex --oss --local-provider ollama -m qwen3-coder:30b
```

---

## Setup Complete!

All steps finished:
- Ollama with GPU acceleration via nixGL
- qwen3:14b and qwen3-coder:30b models
- OpenAI-compatible API at localhost:11434
- Codex CLI integration

---

## Date: 2026-01-25 (continued)

### MCP Tool Calling Research

Researched which models are best at MCP tool calling for local deployment.

**Key Findings:**

1. **MCP-Bench Results** (Accenture, NeurIPS 2025):
   - qwen3-30b-a3b: 0.627 (#10 overall)
   - gemma-3-27b-it: 0.582 (#13)
   - llama-3-3-70b: 0.558 (#14)

2. **BFCL v3 Results** (Qwen3-Coder):
   - Overall: 71.99%
   - Simple/multiple calls: 94-95%
   - Parallel calls: 37-55% (weakness across all models)

3. **Native MCP Support**:
   - Qwen3 has best ecosystem via Qwen-Agent framework
   - Gemma/Phi lack native MCP frameworks

**Recommendation**: Qwen3-Coder-30B-A3B is the top choice for MCP workloads — best benchmark scores in VRAM budget + native MCP support.

Updated `local_llm_candidates.md` with full benchmark tables and recommendations.

---

## Date: 2026-01-26

### Attempted: vLLM via Nix (FAILED)

**Goal**: Add vLLM from nixpkgs unstable for better tool calling support than Ollama.

**Attempt 1**: Added `pkgsUnstable.vllm` wrapped with nixGL
- **Result**: Installed but showed `0.14.0+cpu` - CUDA not detected

**Attempt 2**: Enabled `cudaSupport = true` and `cudaCapabilities = ["8.9"]` in nixpkgs config
- **Result**: Build failed on `bitsandbytes-0.49.1.drv`
- **Error**: CMake couldn't find CUDA compiler during build phase
```
CMakeDetermineCUDACompiler.cmake:162 (CMAKE_DETERMINE_COMPILER_ID)
-- Configuring incomplete, errors occurred!
```

**Root Cause**: Building CUDA packages from source in nixpkgs on non-NixOS systems is problematic. The CUDA toolkit paths aren't properly configured for the build environment.

**Conclusion**: Reverted to CPU-only vLLM in nix. For CUDA vLLM, use pip installation instead.

### Alternative: vLLM via pip (Recommended)

```bash
# Create venv with system site-packages (for nixGL access)
python3 -m venv ~/.local/vllm-env --system-site-packages

# Activate and install
source ~/.local/vllm-env/bin/activate
pip install vllm

# Run with nixGL for GPU access
nixGL vllm serve qwen3:14b --port 8000
```

This approach uses pip's pre-built CUDA wheels which have proper driver detection.
