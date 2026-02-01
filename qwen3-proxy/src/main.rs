mod config;
mod error;
mod translation;
mod types;

use axum::{
    body::Body,
    extract::State,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::StreamExt;
use reqwest::Client;
use serde_json::json;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::{debug, error, info};

use crate::config::{LISTEN_ADDR, UPSTREAM_URL};
use crate::error::ProxyError;
use crate::translation::{transform_response, StreamingToolCallDetector};
use crate::types::{
    ChatCompletionChunk, ChatCompletionRequest, ChatCompletionResponse, ResponsesRequest,
    ResponsesResponse,
};

#[derive(Clone)]
struct AppState {
    client: Client,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("qwen3_proxy=debug".parse()?),
        )
        .init();

    let state = AppState {
        client: Client::new(),
    };

    let app = Router::new()
        .route("/v1/chat/completions", post(chat_completions))
        .route("/v1/responses", post(responses_api))
        .route("/v1/models", get(list_models))
        .route("/health", get(health_check))
        .with_state(Arc::new(state));

    info!("Starting qwen3-proxy on {}", *LISTEN_ADDR);
    info!("Proxying to {}", *UPSTREAM_URL);

    let listener = TcpListener::bind(&*LISTEN_ADDR).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

async fn health_check() -> impl IntoResponse {
    Json(json!({"status": "ok"}))
}

async fn list_models(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, ProxyError> {
    let url = format!("{}/v1/models", *UPSTREAM_URL);
    let response = state.client.get(&url).send().await?;
    let body: serde_json::Value = response.json().await?;
    Ok(Json(body))
}

async fn responses_api(
    State(state): State<Arc<AppState>>,
    Json(request): Json<ResponsesRequest>,
) -> Result<Response, ProxyError> {
    debug!("Received responses API request, converting to chat completions");
    debug!("Request model: {}", request.model);
    debug!(
        "Request has instructions: {}",
        request.instructions.is_some()
    );
    debug!("Request has tools: {}", request.tools.is_some());
    if let Some(tools) = &request.tools {
        debug!("Number of tools: {}", tools.len());
        for tool in tools.iter().take(3) {
            debug!("  Tool: {:?} - {:?}", tool.tool_type, tool.name);
        }
        if tools.len() > 3 {
            debug!("  ... and {} more tools", tools.len() - 3);
        }
    }

    let messages = request.to_chat_messages();
    debug!("Converted to {} chat messages", messages.len());
    for (msg_idx, msg) in messages.iter().enumerate() {
        let content_preview = msg
            .content
            .as_ref()
            .map(|content| {
                if content.len() > 100 {
                    format!("{}...", &content[..100])
                } else {
                    content.clone()
                }
            })
            .unwrap_or_else(|| "<none>".to_string());
        debug!(
            "  Message {}: role={}, content={}",
            msg_idx, msg.role, content_preview
        );
    }

    let chat_request = ChatCompletionRequest {
        model: request.model.clone(),
        messages,
        tools: request.to_chat_tools(),
        tool_choice: None,
        stream: request.stream,
        other: request.other.clone(),
    };

    let url = format!("{}/v1/chat/completions", *UPSTREAM_URL);
    let is_streaming = chat_request.stream;

    debug!(
        "Forwarding to {} as chat completions, streaming={}",
        url, is_streaming
    );

    let response = state.client.post(&url).json(&chat_request).send().await?;

    if response.status().is_success() {
        if is_streaming {
            handle_streaming_responses_api(response).await
        } else {
            handle_non_streaming_responses_api(response).await
        }
    } else {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        error!("Upstream error: {} - {}", status, body);
        Err(ProxyError::Internal(format!(
            "Upstream returned {}: {}",
            status, body
        )))
    }
}

async fn handle_non_streaming_responses_api(
    response: reqwest::Response,
) -> Result<Response, ProxyError> {
    let upstream_response: ChatCompletionResponse = response.json().await?;
    debug!("Received chat completion response, transforming to responses API format...");

    let transformed = transform_response(upstream_response);
    let responses_response = ResponsesResponse::from_chat_response(transformed);

    Ok(Json(responses_response).into_response())
}

async fn handle_streaming_responses_api(
    response: reqwest::Response,
) -> Result<Response, ProxyError> {
    debug!("Handling streaming responses API");

    let stream = async_stream::stream! {
        let mut byte_stream = response.bytes_stream();
        let mut buffer = String::new();
        let response_id = format!("resp_{}", uuid::Uuid::new_v4().simple());
        let item_id = format!("item_{}", uuid::Uuid::new_v4().simple());
        let mut sent_created = false;
        let mut accumulated_content = String::new();
        let mut in_tool_call = false;

        while let Some(chunk_result) = byte_stream.next().await {
            match chunk_result {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    buffer.push_str(&text);

                    while let Some(line_end) = buffer.find('\n') {
                        let line = buffer[..line_end].trim().to_string();
                        buffer = buffer[line_end + 1..].to_string();

                        if line.is_empty() || line == "data: [DONE]" {
                            continue;
                        }

                        if let Some(json_str) = line.strip_prefix("data: ") {
                            match serde_json::from_str::<ChatCompletionChunk>(json_str) {
                                Ok(chunk) => {
                                    if !sent_created {
                                        let created_event = json!({
                                            "type": "response.created",
                                            "response": {
                                                "id": &response_id,
                                                "object": "response",
                                                "status": "in_progress",
                                                "model": &chunk.model,
                                                "output": []
                                            }
                                        });
                                        yield Ok::<_, std::io::Error>(format!("event: response.created\ndata: {}\n\n", created_event));

                                        let item_event = json!({
                                            "type": "response.output_item.added",
                                            "output_index": 0,
                                            "item": {
                                                "type": "message",
                                                "id": &item_id,
                                                "role": "assistant",
                                                "content": []
                                            }
                                        });
                                        yield Ok(format!("event: response.output_item.added\ndata: {}\n\n", item_event));

                                        let content_part_event = json!({
                                            "type": "response.content_part.added",
                                            "item_id": &item_id,
                                            "output_index": 0,
                                            "content_index": 0,
                                            "part": {
                                                "type": "text",
                                                "text": ""
                                            }
                                        });
                                        yield Ok(format!("event: response.content_part.added\ndata: {}\n\n", content_part_event));

                                        sent_created = true;
                                    }

                                    if let Some(choice) = chunk.choices.first() {
                                        if let Some(content) = &choice.delta.content {
                                            accumulated_content.push_str(content);

                                            if content.contains("<tool_call>") {
                                                in_tool_call = true;
                                            }

                                            if !in_tool_call {
                                                let delta_event = json!({
                                                    "type": "response.output_text.delta",
                                                    "item_id": &item_id,
                                                    "output_index": 0,
                                                    "content_index": 0,
                                                    "delta": content
                                                });
                                                debug!("Emitting text delta: {}", content);
                                                yield Ok(format!("event: response.output_text.delta\ndata: {}\n\n", delta_event));
                                            }
                                        }

                                        if choice.finish_reason.is_some() {
                                            if in_tool_call && accumulated_content.contains("</tool_call>") {
                                                use crate::translation::xml_parser::{parse_qwen3_tool_calls, to_openai_tool_calls, extract_non_tool_content};

                                                let tool_calls = to_openai_tool_calls(parse_qwen3_tool_calls(&accumulated_content));

                                                if let Some(non_tool_text) = extract_non_tool_content(&accumulated_content) {
                                                    let text_event = json!({
                                                        "type": "response.output_text.delta",
                                                        "item_id": &item_id,
                                                        "output_index": 0,
                                                        "content_index": 0,
                                                        "delta": non_tool_text
                                                    });
                                                    yield Ok(format!("event: response.output_text.delta\ndata: {}\n\n", text_event));
                                                }

                                                for (tool_idx, tool_call) in tool_calls.iter().enumerate() {
                                                    let tool_item_event = json!({
                                                        "type": "response.output_item.added",
                                                        "output_index": tool_idx + 1,
                                                        "item": {
                                                            "type": "function_call",
                                                            "id": &tool_call.id,
                                                            "call_id": &tool_call.id,
                                                            "name": &tool_call.function.name,
                                                            "arguments": ""
                                                        }
                                                    });
                                                    yield Ok(format!("event: response.output_item.added\ndata: {}\n\n", tool_item_event));

                                                    let args_event = json!({
                                                        "type": "response.function_call_arguments.delta",
                                                        "item_id": &tool_call.id,
                                                        "output_index": tool_idx + 1,
                                                        "delta": &tool_call.function.arguments
                                                    });
                                                    yield Ok(format!("event: response.function_call_arguments.delta\ndata: {}\n\n", args_event));

                                                    let args_done_event = json!({
                                                        "type": "response.function_call_arguments.done",
                                                        "item_id": &tool_call.id,
                                                        "output_index": tool_idx + 1,
                                                        "arguments": &tool_call.function.arguments
                                                    });
                                                    yield Ok(format!("event: response.function_call_arguments.done\ndata: {}\n\n", args_done_event));
                                                }
                                            }

                                            let text_done_event = json!({
                                                "type": "response.output_text.done",
                                                "item_id": &item_id,
                                                "output_index": 0,
                                                "content_index": 0,
                                                "text": if in_tool_call {
                                                    use crate::translation::xml_parser::extract_non_tool_content;
                                                    extract_non_tool_content(&accumulated_content).unwrap_or_default()
                                                } else {
                                                    accumulated_content.clone()
                                                }
                                            });
                                            yield Ok(format!("event: response.output_text.done\ndata: {}\n\n", text_done_event));

                                            let item_done_event = json!({
                                                "type": "response.output_item.done",
                                                "output_index": 0,
                                                "item": {
                                                    "type": "message",
                                                    "id": &item_id,
                                                    "role": "assistant"
                                                }
                                            });
                                            yield Ok(format!("event: response.output_item.done\ndata: {}\n\n", item_done_event));
                                        }
                                    }
                                }
                                Err(parse_err) => {
                                    debug!("Failed to parse chunk: {} - {}", parse_err, json_str);
                                }
                            }
                        }
                    }
                }
                Err(stream_err) => {
                    error!("Stream error: {}", stream_err);
                    break;
                }
            }
        }

        let done_event = json!({
            "type": "response.completed",
            "response": {
                "id": &response_id,
                "object": "response",
                "status": "completed"
            }
        });
        yield Ok(format!("event: response.completed\ndata: {}\n\n", done_event));
    };

    let body = Body::from_stream(stream);

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .header(header::CONNECTION, "keep-alive")
        .body(body)
        .unwrap())
}

async fn chat_completions(
    State(state): State<Arc<AppState>>,
    Json(request): Json<ChatCompletionRequest>,
) -> Result<Response, ProxyError> {
    let url = format!("{}/v1/chat/completions", *UPSTREAM_URL);
    let is_streaming = request.stream;

    debug!("Forwarding request to {}, streaming={}", url, is_streaming);

    let response = state.client.post(&url).json(&request).send().await?;

    if response.status().is_success() {
        if is_streaming {
            handle_streaming_response(response).await
        } else {
            handle_non_streaming_response(response).await
        }
    } else {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        error!("Upstream error: {} - {}", status, body);
        Err(ProxyError::Internal(format!(
            "Upstream returned {}: {}",
            status, body
        )))
    }
}

async fn handle_non_streaming_response(
    response: reqwest::Response,
) -> Result<Response, ProxyError> {
    let upstream_response: ChatCompletionResponse = response.json().await?;
    debug!("Received non-streaming response, transforming...");

    let transformed = transform_response(upstream_response);

    if let Some(choice) = transformed.choices.first() {
        if choice.message.tool_calls.is_some() {
            debug!("Transformed response contains tool calls");
        }
    }

    Ok(Json(transformed).into_response())
}

async fn handle_streaming_response(response: reqwest::Response) -> Result<Response, ProxyError> {
    debug!("Handling streaming response");

    let stream = async_stream::stream! {
        let mut detector = StreamingToolCallDetector::new();
        let mut byte_stream = response.bytes_stream();
        let mut buffer = String::new();

        while let Some(chunk_result) = byte_stream.next().await {
            match chunk_result {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes);
                    buffer.push_str(&text);

                    while let Some(line_end) = buffer.find('\n') {
                        let line = buffer[..line_end].trim().to_string();
                        buffer = buffer[line_end + 1..].to_string();

                        if line.is_empty() || line == "data: [DONE]" {
                            if line == "data: [DONE]" {
                                continue;
                            }
                            continue;
                        }

                        if let Some(json_str) = line.strip_prefix("data: ") {
                            match serde_json::from_str::<ChatCompletionChunk>(json_str) {
                                Ok(chunk) => {
                                    let is_final = chunk.choices.first()
                                        .map(|ch| ch.finish_reason.is_some())
                                        .unwrap_or(false);

                                    let transformed = if is_final {
                                        detector.finalize(chunk)
                                    } else {
                                        detector.process_chunk(chunk)
                                    };

                                    for transformed_chunk in transformed {
                                        let json = serde_json::to_string(&transformed_chunk).unwrap();
                                        yield Ok::<_, std::io::Error>(format!("data: {}\n\n", json));
                                    }
                                }
                                Err(parse_err) => {
                                    debug!("Failed to parse chunk: {} - {}", parse_err, json_str);
                                }
                            }
                        }
                    }
                }
                Err(stream_err) => {
                    error!("Stream error: {}", stream_err);
                    break;
                }
            }
        }

        yield Ok("data: [DONE]\n\n".to_string());
    };

    let body = Body::from_stream(stream);

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .header(header::CONNECTION, "keep-alive")
        .body(body)
        .unwrap())
}
