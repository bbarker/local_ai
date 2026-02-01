use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::types::{FunctionCall, ToolCall};

static TOOL_CALL_BLOCK_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?s)<tool_call>(.*?)</tool_call>").unwrap());

static FUNCTION_NAME_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<function=([^>]+)>").unwrap());

static PARAMETER_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"<parameter=([^>]+)>([^<]*)</parameter>").unwrap());

#[derive(Debug, Clone)]
pub struct ParsedToolCall {
    pub name: String,
    pub arguments: Value,
}

pub fn contains_tool_call(content: &str) -> bool {
    content.contains("<tool_call>")
}

pub fn contains_complete_tool_call(content: &str) -> bool {
    content.contains("</tool_call>")
}

pub fn parse_qwen3_tool_calls(content: &str) -> Vec<ParsedToolCall> {
    let mut tool_calls = Vec::new();

    for cap in TOOL_CALL_BLOCK_RE.captures_iter(content) {
        let block = &cap[1];

        if let Some(parsed) = parse_qwen3_coder_format(block) {
            tool_calls.push(parsed);
        } else if let Some(parsed) = parse_hermes_json_format(block) {
            tool_calls.push(parsed);
        }
    }

    tool_calls
}

fn parse_qwen3_coder_format(block: &str) -> Option<ParsedToolCall> {
    let name = FUNCTION_NAME_RE
        .captures(block)?
        .get(1)?
        .as_str()
        .to_string();

    let mut args = serde_json::Map::new();
    for param_cap in PARAMETER_RE.captures_iter(block) {
        let param_name = param_cap.get(1)?.as_str().to_string();
        let param_value = param_cap.get(2)?.as_str().to_string();
        args.insert(param_name, Value::String(param_value));
    }

    Some(ParsedToolCall {
        name,
        arguments: Value::Object(args),
    })
}

fn parse_hermes_json_format(block: &str) -> Option<ParsedToolCall> {
    let trimmed = block.trim();

    if !trimmed.starts_with('{') {
        return None;
    }

    let parsed: Value = serde_json::from_str(trimmed).ok()?;

    let name = parsed.get("name")?.as_str()?.to_string();
    let arguments = parsed.get("arguments").cloned().unwrap_or(json!({}));

    Some(ParsedToolCall { name, arguments })
}

pub fn to_openai_tool_calls(parsed: Vec<ParsedToolCall>) -> Vec<ToolCall> {
    parsed
        .into_iter()
        .map(|tool| {
            let id = format!("call_{}", Uuid::new_v4().simple());
            ToolCall {
                id,
                call_type: "function".to_string(),
                function: FunctionCall {
                    name: tool.name,
                    arguments: serde_json::to_string(&tool.arguments).unwrap_or_default(),
                },
            }
        })
        .collect()
}

pub fn extract_non_tool_content(content: &str) -> Option<String> {
    let cleaned = TOOL_CALL_BLOCK_RE.replace_all(content, "");
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_qwen3_coder_format() {
        let content = r#"<tool_call>
<function=execute_command>
<parameter=command>ls -la</parameter>
</function>
</tool_call>"#;

        let calls = parse_qwen3_tool_calls(content);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "execute_command");
        assert_eq!(calls[0].arguments["command"], "ls -la");
    }

    #[test]
    fn test_parse_multiple_params() {
        let content = r#"<tool_call>
<function=write_file>
<parameter=path>/tmp/test.txt</parameter>
<parameter=content>Hello World</parameter>
</function>
</tool_call>"#;

        let calls = parse_qwen3_tool_calls(content);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "write_file");
        assert_eq!(calls[0].arguments["path"], "/tmp/test.txt");
        assert_eq!(calls[0].arguments["content"], "Hello World");
    }

    #[test]
    fn test_to_openai_format() {
        let parsed = vec![ParsedToolCall {
            name: "test_func".to_string(),
            arguments: json!({"arg1": "value1"}),
        }];

        let openai_calls = to_openai_tool_calls(parsed);
        assert_eq!(openai_calls.len(), 1);
        assert!(openai_calls[0].id.starts_with("call_"));
        assert_eq!(openai_calls[0].call_type, "function");
        assert_eq!(openai_calls[0].function.name, "test_func");
    }

    #[test]
    fn test_extract_non_tool_content() {
        let content =
            "Here is my response:\n<tool_call>\n<function=test>\n</function>\n</tool_call>";
        let non_tool = extract_non_tool_content(content);
        assert_eq!(non_tool, Some("Here is my response:".to_string()));
    }

    #[test]
    fn test_no_tool_calls() {
        let content = "Just a regular response with no tool calls.";
        assert!(!contains_tool_call(content));
        assert!(parse_qwen3_tool_calls(content).is_empty());
    }

    #[test]
    fn test_parse_qwen3_json_format() {
        let content = r#"<tool_call>
{"name": "shell", "arguments": {"command": "ls -la"}}
</tool_call>"#;

        let calls = parse_qwen3_tool_calls(content);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "shell");
        assert_eq!(calls[0].arguments["command"], "ls -la");
    }

    #[test]
    fn test_parse_qwen3_json_format_multiline() {
        let content = r#"<tool_call>
{
  "name": "shell",
  "arguments": {
    "command": "ls -la"
  }
}
</tool_call>"#;

        let calls = parse_qwen3_tool_calls(content);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "shell");
        assert_eq!(calls[0].arguments["command"], "ls -la");
    }
}
