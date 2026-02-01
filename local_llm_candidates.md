# Local LLM Candidates for RTX 4080 + Ryzen 9 7900X3D

## System Resource Summary

| Component | Spec | Notes |
|-----------|------|-------|
| GPU | NVIDIA RTX 4080, 16GB VRAM | ~2.1GB used by X11/desktop |
| CPU | AMD Ryzen 9 7900X3D, 12c/24t | 96MB 3D V-Cache (excellent for CPU inference) |
| RAM | 128GB DDR5 | ~9GB free currently; more available if services freed |
| **VRAM budget for LLM** | **~12-13GB** | Leaves 3-4GB for X + apps |
| Use case | Coding + general reasoning | Priority on code generation and logical tasks |

---

## Pareto-Front Model Candidates

Ranked by efficiency vs capability tradeoff within the ~12-13GB VRAM budget.

### 1. GPT-OSS 20B (MoE, 3.6B active params)

- **Architecture**: Mixture-of-Experts, 20B total / 3.6B active per token
- **Key benchmarks**: LiveCodeBench 0.777, AIME 0.8
- **Why it's here**: Best all-rounder — MoE means you get 20B-class quality at 3.6B inference cost. Excels at both coding and reasoning tasks.
- **Quantization**: Q4_K_M fits comfortably in ~6-8GB VRAM depending on context
- **Context**: 32K default

### 2. Qwen3 14B (Reasoning mode)

- **Architecture**: Dense 14B transformer with thinking/non-thinking modes
- **Key benchmarks**: MMLU-Pro 0.774, strong on math/academic tasks
- **Why it's here**: Best dense model for academic reasoning and structured problem-solving in this VRAM tier.
- **Quantization**: Q4_K_M ~9-10GB VRAM; Q5_K_M ~11-12GB (tight but feasible)
- **Context**: 32K (128K with RoPE scaling, increases VRAM)

### 3. Phi-4 Reasoning Plus (14B)

- **Architecture**: Dense 14B, fine-tuned for instruction following
- **Key benchmarks**: IFBench 0.849 (best instruction following in class)
- **Why it's here**: When you need the model to precisely follow complex multi-step instructions — ideal for structured coding prompts and agentic workflows.
- **Quantization**: Q4_K_M ~9-10GB VRAM
- **Context**: 16K default

### 4. Qwen3-Coder-30B-A3B (MoE, 3B active params)

- **Architecture**: Mixture-of-Experts, 30B total / 3B active per token
- **Key benchmarks**: Competitive on HumanEval, SWE-bench style tasks
- **Why it's here**: Coding specialist with massive 262K context window — ideal for large file analysis and multi-file refactoring.
- **Quantization**: Q4_K_M ~8-10GB VRAM (MoE weights are sparse); long context increases KV cache
- **Context**: 262K (but VRAM scales with context used)

### 5. Gemma 2 9B

- **Architecture**: Dense 9B transformer
- **Key benchmarks**: Strong general performance for size class
- **Why it's here**: Fast mid-range all-rounder. Lower latency than 14B models, good for rapid iteration and chat-style usage.
- **Quantization**: Q4_K_M ~6GB VRAM; Q8_0 ~10GB (can run at higher quant)
- **Context**: 8K default

### 6. Qwen3-Coder-7B

- **Architecture**: Dense 7B, coding-focused fine-tune
- **Key benchmarks**: Solid HumanEval/MBPP for size class
- **Why it's here**: Lightweight fast coding option — lowest latency, good for autocomplete-style usage or high-throughput batch tasks.
- **Quantization**: Q4_K_M ~5GB; can run Q8_0 at ~8GB comfortably
- **Context**: 32K default

---

## Comparison Table

| Model | Active Params | VRAM (Q4_K_M) | tok/s (est.) | Strengths | Weaknesses |
|-------|--------------|---------------|--------------|-----------|------------|
| GPT-OSS 20B | 3.6B (MoE) | ~7-8GB | 40-60 | Best overall quality/speed ratio; coding + reasoning | Newer model, less community tooling |
| Qwen3 14B | 14B (dense) | ~9-10GB | 20-30 | Math, academic, structured reasoning | Slower than MoE options; tight at Q5 |
| Phi-4 Reasoning+ | 14B (dense) | ~9-10GB | 20-30 | Instruction following, agentic tasks | Less creative/open-ended |
| Qwen3-Coder-30B-A3B | 3B (MoE) | ~8-10GB | 35-55 | 262K context, code specialist | Weaker on non-code tasks |
| Gemma 2 9B | 9B (dense) | ~6GB | 35-50 | Fast, good general quality | Not as strong on hard reasoning |
| Qwen3-Coder-7B | 7B (dense) | ~5GB | 50-70 | Fastest, low resource | Weakest on complex tasks |

*tok/s estimates assume RTX 4080 with llama.cpp CUDA backend, Q4_K_M, short-medium context.*

---

## Practical Notes

### Quantization Guide

| Quant Level | Quality Loss | Size Ratio | When to Use |
|-------------|-------------|------------|-------------|
| Q8_0 | Negligible | ~50% of FP16 | When VRAM allows; best quality |
| Q6_K | Very small | ~42% of FP16 | Good balance for 9B models |
| Q5_K_M | Small | ~36% of FP16 | Sweet spot for 14B on 16GB |
| Q4_K_M | Moderate | ~30% of FP16 | Default recommendation for 14B+ |
| Q3_K_M | Noticeable | ~25% of FP16 | Only if nothing else fits |

**Rule of thumb**: Stay at Q4_K_M or above. Below Q4, coding accuracy degrades noticeably.

### Context Length vs VRAM Tradeoffs

- KV cache grows linearly with context length
- At Q4_K_M, each 1K tokens of context uses roughly:
  - 7B model: ~50-80MB additional VRAM
  - 14B model: ~100-150MB additional VRAM
  - MoE models: varies, but generally lighter per-token
- **Practical limit**: On 12-13GB budget, a 14B Q4_K_M model can handle ~8-16K context comfortably. For 32K+, prefer the MoE models or drop to 9B/7B.
- Qwen3-Coder-30B-A3B's 262K context is theoretical max — practical limit on this hardware is ~32-64K before VRAM pressure.

### Runtime Tooling

| Tool | Pros | Cons | Best For |
|------|------|------|----------|
| **Ollama** | Dead simple setup, model library, API compatible | Less control over parameters, slightly higher overhead | Quick start, API serving, multiple models |
| **llama.cpp (server)** | Maximum performance, fine-grained control, latest quant support | Manual model management, more CLI work | Maximum throughput, custom configs |
| **vLLM** | Best batched throughput, OpenAI-compatible API | Higher VRAM overhead, overkill for single-user | Multi-request serving |
| **text-generation-webui** | GUI, easy A/B testing | Resource overhead from UI | Experimentation and comparison |

**Recommendation**: Start with **Ollama** for convenience, switch to **llama.cpp server** if you need more performance or control. Both support CUDA offload and work well with the RTX 4080.

```bash
# Ollama quick start
ollama pull qwen3:14b        # or whatever model
ollama run qwen3:14b

# llama.cpp server (more control)
./llama-server -m model.gguf -ngl 99 -c 8192 --port 8080
```

---

## Agentic Tool Compatibility (Claude Code & Codex CLI)

### How It Works

Both Claude Code and OpenAI's Codex CLI are agentic coding tools that use LLMs with **tool/function calling** to read files, run commands, and edit code autonomously. Using them with local models requires exposing your local model as an API endpoint and (for Claude Code) translating between API formats.

#### Codex CLI (Direct — OpenAI-compatible API)

Codex CLI natively speaks the OpenAI Chat Completions format. Point it at any local OpenAI-compatible server:

```bash
# With Ollama
export OPENAI_BASE_URL=http://localhost:11434/v1
export OPENAI_API_KEY=ollama
codex --model qwen3:14b

# With llama.cpp server
export OPENAI_BASE_URL=http://localhost:8080/v1
export OPENAI_API_KEY=dummy
codex --model local-model
```

Or persist in `~/.codex/config.toml`:
```toml
[model_providers.ollama]
name = "Ollama"
base_url = "http://localhost:11434/v1"
```

**Requirement**: The model must support **function/tool calling** in its chat template for agentic features (file editing, shell commands) to work.

#### Claude Code (Proxy Required — Anthropic Messages API)

Claude Code speaks Anthropic's Messages API, not OpenAI's format. To use local models, you need a **translation proxy** between the two formats:

```
Claude Code → Anthropic Messages API → [Proxy] → OpenAI Chat Completions → Local Model
```

**Proxy options**:
- [claude-code-proxy](https://github.com/1rgs/claude-code-proxy) — Docker-based, translates Anthropic ↔ OpenAI format
- LiteLLM — general-purpose proxy with Anthropic API translation

```bash
# Start proxy (bridges Anthropic API → local OpenAI-compatible endpoint)
docker run -e OPENAI_BASE_URL=http://host.docker.internal:11434/v1 \
           -p 8082:8082 claude-code-proxy

# Point Claude Code at the proxy
export ANTHROPIC_BASE_URL=http://localhost:8082
export ANTHROPIC_API_KEY=dummy
claude
```

**Caveats**: Extended thinking, prompt caching, and PDF processing are unavailable through the proxy. Adds 50-200ms latency per request.

### Per-Model Compatibility

| Model | Tool Calling | MCP-Bench | Codex CLI | Claude Code (proxy) | Notes |
|-------|:------------:|:---------:|:---------:|:-------------------:|-------|
| GPT-OSS 20B | ⚠️ Unconfirmed | — | ⚠️ Likely | ⚠️ Likely | Verify tool calling in GGUF template |
| **Qwen3 14B** | ✅ Native | ~0.60* | ✅ Works | ✅ Works | Native MCP via Qwen-Agent; best agentic candidate |
| Phi-4 Reasoning+ | ✅ Supported | — | ✅ Works | ✅ Works | Good instruction following, no native MCP |
| **Qwen3-Coder-30B-A3B** | ✅ Native | 0.627 | ✅ Works | ✅ Works | #10 on MCP-Bench; long context + native MCP |
| Gemma 2 9B | ❌ Limited | — | ⚠️ Unreliable | ⚠️ Unreliable | Not optimized for tool calling |
| Gemma 3 27B | ✅ Supported | 0.582 | ✅ Works | ✅ Works | #13 on MCP-Bench; no native MCP framework |
| Qwen3-Coder-7B | ✅ Native | — | ✅ Works | ✅ Works | 7B struggles with complex multi-step plans |

**Legend**: ✅ = reliable, ⚠️ = partial/untested, ❌ = not recommended
*Qwen3-14B MCP-Bench score estimated from family scaling; not directly benchmarked.

### Tool Calling Quality Expectations

Agentic coding requires the model to:
1. Decide *which* tool to call (read file, edit, run shell command)
2. Generate valid JSON arguments for that tool
3. Interpret results and decide next steps
4. Handle errors and retry

**Practical guidance by size**:
- **≥14B dense / ≥20B MoE**: Reliable multi-step tool use. Can handle file edits, test-run-fix loops.
- **7-9B**: Can do simple single-tool calls. Struggles with multi-step plans or error recovery.
- **<7B**: Too unreliable for agentic use. Fine for completions/chat.

### MCP Tool Calling Benchmarks

#### MCP-Bench Results (Accenture, 2025)

[MCP-Bench](https://github.com/Accenture/mcp-bench) evaluates LLMs on realistic multi-step tasks requiring tool use, cross-tool coordination, and planning across 28 MCP servers and 250 tools.

| Model | Overall Score | Rank | Notes |
|-------|--------------|------|-------|
| Claude 3.5 Sonnet | 0.764 | #1 | Frontier benchmark |
| GPT-5 | 0.712 | #4 | |
| **qwen3-235b-a22b** | 0.678 | #6 | Best open-source flagship |
| **qwen3-30b-a3b** | 0.627 | #10 | Best open-source for VRAM budget |
| **gemma-3-27b-it** | 0.582 | #13 | |
| llama-3-3-70b | 0.558 | #14 | Requires more VRAM |
| llama-3-1-8b | 0.428 | #20 | Small model baseline |

**Key insight**: Qwen3-30B-A3B (MoE, 3B active) significantly outperforms Llama 70B on MCP tasks while using ~10x less VRAM. This makes it the top choice for local MCP/tool-calling workloads.

#### BFCL v3 Results (Berkeley Function Calling Leaderboard)

[BFCL](https://gorilla.cs.berkeley.edu/leaderboard.html) evaluates function calling accuracy across simple, multiple, and parallel scenarios.

**Qwen3-Coder-Plus** (representative of Qwen3 family):

| Category | Score | Notes |
|----------|-------|-------|
| Overall | 71.99% | Strong overall |
| simple | 95.5% | Excellent single-function calls |
| multiple | 94.5% | Excellent multi-function calls |
| live_simple | 81.71% | Good on real-world simple calls |
| live_multiple | 80.85% | Good on real-world multi-calls |
| parallel | 55.0% | Weaker on parallel execution |
| live_parallel | 37.5% | Parallel remains challenging |

**Reference scores** (for context):
- Claude Opus 4.1: 70.36% overall (BFCL v4)
- Claude Sonnet 4: 70.29% overall
- GPT-5: 59.22% overall
- Qwen3-32B: 68.2% overall (BFCL)
- Qwen3-235B: 70.8% overall (BFCL v3)

**Key insight**: Qwen3 models excel at simple and multiple function calls (>94%) but struggle with parallel tool execution (~37-55%). This mirrors challenges across all LLMs on parallel tasks.

#### Native MCP Support

| Model Family | MCP Support | Framework |
|--------------|-------------|-----------|
| **Qwen3** | ✅ Native | [Qwen-Agent](https://github.com/QwenLM/Qwen-Agent) - built-in MCP config, tool templates |
| Gemma 2/3 | ⚠️ Limited | No native MCP; FunctionGemma (270M) is specialized variant |
| Phi-4 | ⚠️ Limited | Function calling supported, no native MCP framework |
| Llama 3.x | ⚠️ Limited | Tool calling via prompt engineering, no native MCP |

**Qwen3 MCP Advantage**: Qwen-Agent provides first-class MCP support:
```python
tools = [
    {'mcpServers': {
        'filesystem': {'command': 'npx', 'args': ['-y', '@anthropic/mcp-fs']},
        'fetch': {'command': 'uvx', 'args': ['mcp-server-fetch']}
    }},
    'code_interpreter',  # Built-in tools
]
```

This makes Qwen3 the clear winner for MCP-based agentic workflows on local hardware.

### Recommended Agentic Pairings

| Tool | Best Local Model | Why |
|------|-----------------|-----|
| **Codex CLI** | Qwen3 14B (Q4_K_M) | Native tool calling, strong reasoning, direct OpenAI-compatible |
| **Codex CLI** (speed) | Qwen3-Coder-30B-A3B (Q4_K_M) | Fast MoE inference + long context for large repos |
| **Claude Code** (via proxy) | Qwen3 14B (Q4_K_M) | Most reliable tool calling through the translation layer |

### Quick Start: Codex CLI + Ollama

```bash
# 1. Install Ollama and pull a model
ollama pull qwen3:14b

# 2. Configure Codex CLI
export OPENAI_BASE_URL=http://localhost:11434/v1
export OPENAI_API_KEY=ollama

# 3. Run Codex with local model
codex --model qwen3:14b "refactor this function to use async/await"
```

### Quick Start: Claude Code + Proxy + Ollama

```bash
# 1. Start Ollama with your model
ollama pull qwen3:14b

# 2. Start the claude-code-proxy (translates Anthropic → OpenAI API)
git clone https://github.com/1rgs/claude-code-proxy
cd claude-code-proxy
docker compose up -d  # exposes proxy on port 8082

# 3. Configure and run Claude Code
export ANTHROPIC_BASE_URL=http://localhost:8082
export ANTHROPIC_API_KEY=not-needed
claude
```

> **Note**: Local models through Claude Code proxy will be significantly less capable than Claude itself. Expect degraded performance on complex multi-file refactors. Codex CLI is the more natural fit for local model agentic use since no translation layer is needed.

---

## Recommended Setup (Codex CLI + Ollama)

### Primary: Qwen3 14B (Q4_K_M)
- **Why**: Best all-around reasoning + native tool calling. Reliable multi-step agentic behavior via Codex CLI. Strong on math, structured problems, and code generation.
- **VRAM**: ~9-10GB (Q4_K_M), comfortable context up to ~8-16K tokens.
- **Use for**: General coding, reasoning tasks, refactoring, debugging, anything requiring careful multi-step tool use.

### Secondary: Qwen3-Coder-30B-A3B (Q4_K_M)
- **Why**: Coding specialist with 262K context window and only 3B active params (fast MoE inference). Same Qwen3 tool-calling quality. Ideal for navigating large codebases.
- **VRAM**: ~8-10GB depending on context used; practical context limit ~32-64K on this hardware.
- **Use for**: Large file analysis, multi-file refactoring, long-context code review.

### Switching Between Models in Codex

Both models are available via `/model` in Codex CLI once pulled into Ollama. The switch triggers a VRAM unload/reload (a few seconds):

```
/model qwen3:14b              ← general reasoning + agentic tasks
/model qwen3-coder:30b-a3b    ← code-heavy, long-context work
```

Ollama loads only one model at a time by default, which is correct for the 12-13GB VRAM budget.

### Setup Steps

```bash
# 1. Install Ollama
curl -fsSL https://ollama.com/install.sh | sh

# 2. Pull both models
ollama pull qwen3:14b
ollama pull qwen3-coder:30b-a3b

# 3. Configure Codex CLI (add to ~/.bashrc or ~/.zshrc)
export OPENAI_BASE_URL=http://localhost:11434/v1
export OPENAI_API_KEY=ollama

# 4. Optional: persist in ~/.codex/config.toml
# [model_providers.ollama]
# name = "Ollama"
# base_url = "http://localhost:11434/v1"

# 5. Launch Codex with your default model
codex --model qwen3:14b
```

### Notes
- Both models share the Qwen3 tool-calling format, so agentic behavior is consistent when switching.
- If Ollama isn't running, Codex falls back to OpenAI models (if `OPENAI_API_KEY` is set for OpenAI separately).
- Only one model in VRAM at a time — switching is automatic but takes a few seconds for the load.

### Future Considerations
- If you free up system RAM (128GB available, only ~9GB free currently), CPU offload of layers becomes viable for running even larger models with partial GPU acceleration.
- Monitor the Qwen3 ecosystem for new quantization methods (AQLM, QuIP#) that could allow Q5/Q6 fits for the 14B in the same VRAM budget.
- GPT-OSS 20B is worth revisiting once tool calling support is confirmed in GGUF templates.

---

## MCP Tool Calling Summary

### Winner: Qwen3 Family

For MCP-based agentic workflows on local hardware, **Qwen3 models are the clear choice**:

1. **Best Benchmarks**: Qwen3-30B-A3B ranks #10 on MCP-Bench (0.627), outperforming Llama 70B while using ~10x less VRAM
2. **Native MCP Support**: Qwen-Agent framework provides first-class MCP integration with built-in tool templates
3. **Strong BFCL Scores**: 72% overall, 94%+ on simple/multiple function calls
4. **VRAM Efficient**: MoE architecture (3B active params) fits comfortably in 12-13GB budget

### Recommended Configuration for MCP Workloads

| Use Case | Model | Why |
|----------|-------|-----|
| **Primary (MCP/Agentic)** | Qwen3-Coder-30B-A3B | Best MCP-Bench score in VRAM budget; native MCP support |
| **Fallback (general)** | Qwen3-14B | Stronger reasoning when tool calling isn't primary focus |
| **Speed priority** | Qwen3-8B | Fast inference, acceptable tool calling for simple tasks |

### Key Limitations

- **Parallel tool calling**: All models struggle (~37-55% accuracy). Design workflows to minimize parallel tool dependencies.
- **Gemma**: Despite decent MCP-Bench score (0.582), lacks native MCP framework — requires more prompt engineering.
- **Phi-4**: Good instruction following but no MCP ecosystem; better for non-MCP agentic use.

### Sources
- [MCP-Bench (Accenture)](https://github.com/Accenture/mcp-bench) — NeurIPS 2025 Workshop
- [BFCL v4](https://gorilla.cs.berkeley.edu/leaderboard.html) — Berkeley Function Calling Leaderboard
- [Qwen-Agent](https://github.com/QwenLM/Qwen-Agent) — Native MCP framework for Qwen3
