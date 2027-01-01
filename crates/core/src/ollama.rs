use anyhow::{bail, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Message {
    pub role: String,
    pub content: String,
}

pub async fn chat(model: &str, messages: &[Message], cancel: &AtomicBool, mut on_text: impl FnMut(&str)) -> Result<()> {
    let response = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(std::time::Duration::from_secs(3))
        .build()?
        .post("http://127.0.0.1:11434/api/chat")
        .json(&json!({ "model": model, "messages": messages, "stream": true }))
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("ollama-not-running"))?;
    if !response.status().is_success() {
        let detail: Value = response.json().await.unwrap_or_default();
        bail!("{}", detail["error"].as_str().unwrap_or("Ollama refused the request"));
    }
    let mut stream = response.bytes_stream();
    let mut buffer: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::SeqCst) {
            return Ok(());
        }
        buffer.extend_from_slice(&chunk?);
        while let Some(end) = buffer.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buffer.drain(..=end).collect();
            let Ok(value) = serde_json::from_slice::<Value>(&line) else { continue };
            if let Some(error) = value["error"].as_str() {
                bail!("{error}");
            }
            if let Some(text) = value.pointer("/message/content").and_then(Value::as_str) {
                if !text.is_empty() {
                    on_text(text);
                }
            }
        }
    }
    Ok(())
}
