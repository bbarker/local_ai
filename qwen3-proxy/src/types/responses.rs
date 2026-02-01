use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponsesRequest {
    pub model: String,
    #[serde(default)]
    pub input: ResponseInput,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<ResponseTool>>,
    #[serde(default)]
    pub stream: bool,
    #[serde(flatten)]
    pub other: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(untagged)]
pub enum ResponseInput {
    #[default]
    Empty,
    Text(String),
    Messages(Vec<ResponseInputMessage>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseInputMessage {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<ResponseContent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ResponseContent {
    Text(String),
    Parts(Vec<ContentPart>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ContentPart {
    #[serde(rename = "input_text")]
    InputText { text: String },
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseTool {
    #[serde(rename = "type")]
    pub tool_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameters: Option<Value>,
    #[serde(flatten)]
    pub other: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponsesResponse {
    pub id: String,
    pub object: String,
    pub created_at: i64,
    pub model: String,
    pub output: Vec<ResponseOutput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<ResponseUsage>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ResponseOutput {
    #[serde(rename = "message")]
    Message {
        id: String,
        role: String,
        content: Vec<OutputContent>,
        status: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum OutputContent {
    #[serde(rename = "output_text")]
    OutputText { text: String },
    #[serde(rename = "tool_use")]
    ToolUse {
        id: String,
        name: String,
        input: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseUsage {
    pub input_tokens: i32,
    pub output_tokens: i32,
    pub total_tokens: i32,
}

impl ResponsesRequest {
    pub fn to_chat_messages(&self) -> Vec<super::openai::Message> {
        let mut messages = Vec::new();

        if let Some(instructions) = &self.instructions {
            messages.push(super::openai::Message {
                role: "system".to_string(),
                content: Some(instructions.clone()),
                tool_calls: None,
                tool_call_id: None,
                name: None,
            });
        }

        match &self.input {
            ResponseInput::Empty => {}
            ResponseInput::Text(text) => {
                messages.push(super::openai::Message {
                    role: "user".to_string(),
                    content: Some(text.clone()),
                    tool_calls: None,
                    tool_call_id: None,
                    name: None,
                });
            }
            ResponseInput::Messages(msgs) => {
                for msg in msgs {
                    let content = msg.content.as_ref().map(|ct| match ct {
                        ResponseContent::Text(text) => text.clone(),
                        ResponseContent::Parts(parts) => parts
                            .iter()
                            .filter_map(|part| match part {
                                ContentPart::InputText { text } => Some(text.clone()),
                                ContentPart::Text { text } => Some(text.clone()),
                                ContentPart::Other => None,
                            })
                            .collect::<Vec<_>>()
                            .join("\n"),
                    });
                    let role = match msg.role.as_str() {
                        "developer" => "system".to_string(),
                        other => other.to_string(),
                    };
                    messages.push(super::openai::Message {
                        role,
                        content,
                        tool_calls: None,
                        tool_call_id: None,
                        name: None,
                    });
                }
            }
        }

        messages
    }

    pub fn to_chat_tools(&self) -> Option<Vec<super::openai::Tool>> {
        self.tools.as_ref().map(|tools| {
            tools
                .iter()
                .filter(|tool| tool.tool_type == "function")
                .map(|tool| super::openai::Tool {
                    tool_type: "function".to_string(),
                    function: super::openai::FunctionDef {
                        name: tool.name.clone().unwrap_or_default(),
                        description: tool.description.clone(),
                        parameters: tool.parameters.clone(),
                    },
                })
                .collect()
        })
    }
}

impl ResponsesResponse {
    pub fn from_chat_response(chat_resp: super::openai::ChatCompletionResponse) -> Self {
        let mut output_content = Vec::new();

        if let Some(choice) = chat_resp.choices.first() {
            if let Some(text) = &choice.message.content {
                if !text.is_empty() {
                    output_content.push(OutputContent::OutputText { text: text.clone() });
                }
            }

            if let Some(tool_calls) = &choice.message.tool_calls {
                for tc in tool_calls {
                    output_content.push(OutputContent::ToolUse {
                        id: tc.id.clone(),
                        name: tc.function.name.clone(),
                        input: tc.function.arguments.clone(),
                    });
                }
            }
        }

        let status = chat_resp
            .choices
            .first()
            .and_then(|ch| ch.finish_reason.clone())
            .map(|reason| {
                if reason == "tool_calls" {
                    "completed".to_string()
                } else {
                    "completed".to_string()
                }
            })
            .unwrap_or_else(|| "completed".to_string());

        ResponsesResponse {
            id: chat_resp.id,
            object: "response".to_string(),
            created_at: chat_resp.created,
            model: chat_resp.model,
            output: vec![ResponseOutput::Message {
                id: format!("msg_{}", uuid::Uuid::new_v4().simple()),
                role: "assistant".to_string(),
                content: output_content,
                status: "completed".to_string(),
            }],
            usage: chat_resp.usage.map(|usage| ResponseUsage {
                input_tokens: usage.prompt_tokens,
                output_tokens: usage.completion_tokens,
                total_tokens: usage.total_tokens,
            }),
            status,
        }
    }
}
