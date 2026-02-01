# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Tests

When writing tests, run them before implementing fixes to verify they fail (thus correctly
capturing the problematic behavior).

## Code Style (very important)

Prefer functional style when reasonable (iterators over loops, HoFs, no early returns or explicit returns).

Bad:

```rust
if !response.is_success() {
    return Err(error);
}
// handle success
```

Good:

```rust
if response.is_success() {
    // handle success
} else {
    Err(error)
}
```

Avoid using single-character variable names, especially if their scope is more than one line.
Two characters can be ok (like 'ii' instead of 'i'; 'ch' instead of 'c', 'er' instead of 'e', etc.).

File names and types should start with general words and move towards more specific, e.g.
"ResponseTransform" instead of "TransformResponse". This allows for better discoverability.

Avoid using stringly-typed logic where possible; prefer enums or `const` strings.

For imports, prefer importing the namespace at the top so you don't need to use
long namespaces at usage sites.

### Scripting

Write scripts in the Nu language (.nu; https://www.nushell.sh/book/scripts.html),
not bash, Python, etc.

## Common Commands

### Build and Test
- `cargo build` - Build the project
- `cargo build --release` - Build optimized release binary
- `cargo test` - Run all tests
- `cargo clippy --all-targets --all-features -- -Dwarnings` - Run lints
- `cargo fmt` - Format code

### Run
- `cargo run` - Run with default settings (localhost:8080 -> localhost:11434)
- `RUST_LOG=debug cargo run` - Run with debug logging
- `LISTEN_ADDR=0.0.0.0:9000 UPSTREAM_URL=http://other:11434 cargo run` - Custom config

### Test Endpoints
```bash
# Health check
curl http://localhost:8080/health

# List models (passthrough)
curl http://localhost:8080/v1/models

# Non-streaming completion
curl http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -d '{"model":"qwen3:14b","messages":[{"role":"user","content":"Hello"}]}'

# Streaming completion
curl http://localhost:8080/v1/chat/completions \
  -H "Content-Type: application/json" \
  -d '{"model":"qwen3:14b","messages":[{"role":"user","content":"Hello"}],"stream":true}'
```

## Architecture Overview

### Purpose
This proxy translates Qwen3 XML tool call format to OpenAI-compatible format. Qwen3 models
output tool calls as XML in the content field; this proxy parses the XML and transforms
responses to use the standard OpenAI `tool_calls` field.

### Request Flow
```
Codex CLI  ─────>  Rust Proxy (:8080)  ─────>  Ollama (:11434)
           OpenAI    │                  OpenAI
           format    │                  (passthrough)
                     v
              XML Parser
              (response only)
```

Requests pass through unchanged. Only responses are transformed when they contain
`<tool_call>` XML blocks.

### Key Modules
- `main.rs` - Axum HTTP server with `/v1/chat/completions`, `/v1/models`, `/health`
- `config.rs` - Environment configuration (LISTEN_ADDR, UPSTREAM_URL)
- `error.rs` - Error types with Axum response conversion
- `types/openai.rs` - OpenAI API request/response structs
- `translation/xml_parser.rs` - Regex-based XML parsing for tool calls
- `translation/response.rs` - Response transformation and streaming state machine

### XML Format Handled
```xml
<tool_call>
<function=execute_command>
<parameter=command>ls -la</parameter>
</function>
</tool_call>
```

Transforms to:
```json
{
  "tool_calls": [{
    "id": "call_abc123",
    "type": "function",
    "function": { "name": "execute_command", "arguments": "{\"command\": \"ls -la\"}" }
  }],
  "finish_reason": "tool_calls"
}
```

### Environment Variables
- `LISTEN_ADDR` - Address to listen on (default: `0.0.0.0:8080`)
- `UPSTREAM_URL` - Ollama server URL (default: `http://localhost:11434`)
- `RUST_LOG` - Logging level (default: `qwen3_proxy=debug`)
