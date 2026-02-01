# Local LLM Setup

Local Ollama installation with GPU acceleration via nixGL.

## Models

| Model | Size | Use Case |
|-------|------|----------|
| `qwen3:14b` | 9.3GB | General reasoning |
| `qwen3-coder:30b` | 18GB | Coding tasks (MoE: 3.3B active) |

## Usage

```bash
# Start server (if not running)
ollama serve

# Interactive chat
ollama run qwen3:14b
ollama run qwen3-coder:30b

# One-off query
ollama run qwen3:14b "your question here"

# Check loaded models
ollama ps

# Manually unload a model
ollama stop qwen3:14b
```

## Auto-unload

Models stay loaded in VRAM for **5 minutes** after the last request, then auto-unload. This speeds up repeated queries while freeing memory when idle.

## OpenAI-compatible API

```bash
curl http://localhost:11434/v1/models
curl http://localhost:11434/v1/chat/completions \
  -H "Content-Type: application/json" \
  -d '{"model": "qwen3:14b", "messages": [{"role": "user", "content": "Hello"}]}'
```

## Codex CLI

Add the config from [`codex-ollama-config.toml`](codex-ollama-config.toml) to `~/.codex/config.toml`, then:

```bash
# Start with Ollama provider (can switch models with /model)
codex -p ollama

# Or start with a specific model
codex -p qwen          # qwen3:14b
codex -p qwen-coder    # qwen3-coder:30b

# Default OpenAI
codex
```

**Limitation**: `/model` picker only shows OpenAI models, even with Ollama provider. Use profiles to switch:
- [Feature request #4849](https://github.com/openai/codex/issues/4849) tracks adding provider/model switching

## Qwen3 Tool Calling Proxy

For tool calling support with Ollama, use the qwen3-proxy which translates Qwen3's XML tool call format to OpenAI's Responses API format.

### Codex Config Setup

Add to `~/.codex/config.toml`:

```toml
# Qwen3 proxy for tool calling support
[model_providers.qwen3-proxy]
name = "Qwen3 Proxy"
base_url = "http://localhost:8080/v1"
wire_api = "responses"

[profiles.qwen3-proxy]
model_provider = "qwen3-proxy"
model = "qwen3:14b"

[profiles.qwen3-coder-proxy]
model_provider = "qwen3-proxy"
model = "qwen3-coder:30b"
```

### Running

Requires three terminals:

```bash
# Terminal 1: Ollama backend
ollama serve

# Terminal 2: Proxy (translates XML tool calls to OpenAI format)
cd qwen3-proxy
cargo run  # Listens on :8080, proxies to :11434

# Terminal 3: Codex CLI
codex -p qwen3-proxy          # qwen3:14b
codex -p qwen3-coder-proxy    # qwen3-coder:30b
```

### What the Proxy Does

- Translates OpenAI Responses API (`/v1/responses`) to Chat Completions API for Ollama
- Passes Chat Completions requests (`/v1/chat/completions`) through unchanged
- Converts `developer` role (unsupported by Ollama) to `system`
- Detects Qwen3 tool call formats in responses and transforms to OpenAI format:

  **JSON format** (standard Qwen3):
  ```xml
  <tool_call>
  {"name": "shell", "arguments": {"command": "ls -la"}}
  </tool_call>
  ```

  **XML format** (Qwen3-Coder):
  ```xml
  <tool_call>
  <function=shell>
  <parameter=command>ls -la</parameter>
  </function>
  </tool_call>
  ```

- Supports both streaming and non-streaming responses

### Known Limitations

- Qwen3 models may not proactively use tools for exploratory tasks. Try explicit prompts like "Use the shell tool to run ls -la"
- Tool calling quality varies between models; qwen3-coder may perform better for coding tasks

### Environment Variables

- `LISTEN_ADDR` - Proxy listen address (default: `0.0.0.0:8080`)
- `UPSTREAM_URL` - Ollama URL (default: `http://localhost:11434`)
- `RUST_LOG` - Log level (default: `qwen3_proxy=debug`)

See [`qwen3-proxy/CLAUDE.md`](qwen3-proxy/CLAUDE.md) for architecture details.
