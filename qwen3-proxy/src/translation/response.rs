use crate::types::{
    ChatCompletionChunk, ChatCompletionResponse, ChunkChoice, Delta, DeltaFunction, DeltaToolCall,
};

use super::xml_parser::{
    contains_complete_tool_call, contains_tool_call, extract_non_tool_content,
    parse_qwen3_tool_calls, to_openai_tool_calls,
};

pub fn transform_response(mut response: ChatCompletionResponse) -> ChatCompletionResponse {
    for choice in &mut response.choices {
        if let Some(content) = &choice.message.content {
            if contains_tool_call(content) {
                let parsed = parse_qwen3_tool_calls(content);
                if !parsed.is_empty() {
                    let tool_calls = to_openai_tool_calls(parsed);
                    choice.message.tool_calls = Some(tool_calls);
                    choice.message.content = extract_non_tool_content(content);
                    choice.finish_reason = Some("tool_calls".to_string());
                }
            }
        }
    }
    response
}

#[derive(Debug)]
pub struct StreamingToolCallDetector {
    buffer: String,
    in_tool_call: bool,
    tool_calls_emitted: bool,
}

impl StreamingToolCallDetector {
    pub fn new() -> Self {
        Self {
            buffer: String::new(),
            in_tool_call: false,
            tool_calls_emitted: false,
        }
    }

    pub fn process_chunk(&mut self, chunk: ChatCompletionChunk) -> Vec<ChatCompletionChunk> {
        let mut results = Vec::new();

        for choice in &chunk.choices {
            if let Some(content) = &choice.delta.content {
                self.buffer.push_str(content);

                if contains_tool_call(&self.buffer) {
                    self.in_tool_call = true;
                }

                if self.in_tool_call && contains_complete_tool_call(&self.buffer) {
                    let parsed = parse_qwen3_tool_calls(&self.buffer);
                    if !parsed.is_empty() {
                        let tool_calls = to_openai_tool_calls(parsed);
                        let non_tool_content = extract_non_tool_content(&self.buffer);

                        if let Some(text) = non_tool_content {
                            let mut text_chunk = chunk.clone();
                            text_chunk.choices = vec![ChunkChoice {
                                index: choice.index,
                                delta: Delta {
                                    role: Some("assistant".to_string()),
                                    content: Some(text),
                                    tool_calls: None,
                                },
                                finish_reason: None,
                            }];
                            results.push(text_chunk);
                        }

                        for (tool_idx, tool_call) in tool_calls.into_iter().enumerate() {
                            let mut tc_chunk = chunk.clone();
                            tc_chunk.choices = vec![ChunkChoice {
                                index: choice.index,
                                delta: Delta {
                                    role: if tool_idx == 0 {
                                        Some("assistant".to_string())
                                    } else {
                                        None
                                    },
                                    content: None,
                                    tool_calls: Some(vec![DeltaToolCall {
                                        index: tool_idx as i32,
                                        id: Some(tool_call.id),
                                        call_type: Some("function".to_string()),
                                        function: Some(DeltaFunction {
                                            name: Some(tool_call.function.name),
                                            arguments: Some(tool_call.function.arguments),
                                        }),
                                    }]),
                                },
                                finish_reason: None,
                            }];
                            results.push(tc_chunk);
                        }

                        self.buffer.clear();
                        self.in_tool_call = false;
                        self.tool_calls_emitted = true;
                    }
                }
            }
        }

        if !self.in_tool_call && !self.tool_calls_emitted && !self.buffer.is_empty() {
            let content = std::mem::take(&mut self.buffer);
            let mut passthrough = chunk.clone();
            passthrough.choices = chunk
                .choices
                .iter()
                .map(|choice| ChunkChoice {
                    index: choice.index,
                    delta: Delta {
                        role: choice.delta.role.clone(),
                        content: Some(content.clone()),
                        tool_calls: None,
                    },
                    finish_reason: choice.finish_reason.clone(),
                })
                .collect();
            results.push(passthrough);
        }

        results
    }

    pub fn finalize(&mut self, final_chunk: ChatCompletionChunk) -> Vec<ChatCompletionChunk> {
        let mut results = Vec::new();

        if self.in_tool_call && !self.buffer.is_empty() {
            let parsed = parse_qwen3_tool_calls(&self.buffer);
            if !parsed.is_empty() {
                let tool_calls = to_openai_tool_calls(parsed);
                let non_tool_content = extract_non_tool_content(&self.buffer);

                if let Some(text) = non_tool_content {
                    let mut text_chunk = final_chunk.clone();
                    text_chunk.choices = vec![ChunkChoice {
                        index: 0,
                        delta: Delta {
                            role: Some("assistant".to_string()),
                            content: Some(text),
                            tool_calls: None,
                        },
                        finish_reason: None,
                    }];
                    results.push(text_chunk);
                }

                for (tool_idx, tool_call) in tool_calls.into_iter().enumerate() {
                    let mut tc_chunk = final_chunk.clone();
                    tc_chunk.choices = vec![ChunkChoice {
                        index: 0,
                        delta: Delta {
                            role: if tool_idx == 0 {
                                Some("assistant".to_string())
                            } else {
                                None
                            },
                            content: None,
                            tool_calls: Some(vec![DeltaToolCall {
                                index: tool_idx as i32,
                                id: Some(tool_call.id),
                                call_type: Some("function".to_string()),
                                function: Some(DeltaFunction {
                                    name: Some(tool_call.function.name),
                                    arguments: Some(tool_call.function.arguments),
                                }),
                            }]),
                        },
                        finish_reason: None,
                    }];
                    results.push(tc_chunk);
                }

                self.tool_calls_emitted = true;
            }
        }

        let mut done_chunk = final_chunk;
        done_chunk.choices = vec![ChunkChoice {
            index: 0,
            delta: Delta::default(),
            finish_reason: Some(if self.tool_calls_emitted {
                "tool_calls".to_string()
            } else {
                "stop".to_string()
            }),
        }];
        results.push(done_chunk);

        results
    }
}

impl Default for StreamingToolCallDetector {
    fn default() -> Self {
        Self::new()
    }
}
