use crate::cloud_stt::{self, AudioChunkReceiver};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::SinkExt;
use serde_json::{json, Value};
use tauri::{AppHandle, Runtime};
use tokio::time::{timeout, Duration, Instant};
use tokio_tungstenite::{connect_async, tungstenite::Message};

const REALTIME_URL: &str = "wss://api.elevenlabs.io/v1/speech-to-text/realtime";
const BATCH_URL: &str = "https://api.elevenlabs.io/v1/speech-to-text";

pub const QUOTA_ERROR: &str = "ELEVENLABS:quota";

fn provider_error(code: Option<&str>, status: Option<u16>) -> String {
    let category = match code {
        Some("quota_exceeded" | "insufficient_credits") => "quota",
        Some("auth_error" | "invalid_api_key" | "missing_permissions" | "unaccepted_terms") => {
            "auth"
        }
        Some(
            "rate_limited"
            | "rate_limit_exceeded"
            | "concurrent_limit_exceeded"
            | "too_many_concurrent_requests"
            | "commit_throttled"
            | "queue_overflow",
        ) => "rate",
        Some(
            "resource_exhausted" | "system_busy" | "service_unavailable" | "transcriber_error",
        ) => "service",
        _ => match status {
            Some(401 | 403) => "auth",
            Some(429) => "rate",
            Some(500..=599) => "service",
            _ => "unknown",
        },
    };
    log::warn!("ElevenLabs transcription failed: category={category}, http_status={status:?}");
    format!("ELEVENLABS:{category}")
}

fn http_error(status: u16, body: &[u8]) -> String {
    let parsed = serde_json::from_slice::<Value>(body).ok();
    let code = parsed.as_ref().and_then(|value| {
        value
            .pointer("/detail/status")
            .and_then(Value::as_str)
            .or_else(|| value.pointer("/detail/code").and_then(Value::as_str))
            .or_else(|| value.pointer("/error/code").and_then(Value::as_str))
            .or_else(|| value.get("code").and_then(Value::as_str))
    });
    provider_error(code, Some(status))
}

fn realtime_error(event: &Value) -> Option<String> {
    let kind = event.get("message_type")?.as_str()?;
    match kind {
        "error"
        | "auth_error"
        | "quota_exceeded"
        | "transcriber_error"
        | "input_error"
        | "invalid_request"
        | "commit_throttled"
        | "unaccepted_terms"
        | "rate_limited"
        | "queue_overflow"
        | "resource_exhausted"
        | "session_time_limit_exceeded"
        | "chunk_size_exceeded"
        | "insufficient_audio_activity" => {
            let code = event
                .get("code")
                .or_else(|| event.get("error_code"))
                .and_then(Value::as_str)
                .unwrap_or(kind);
            Some(provider_error(Some(code), None))
        }
        _ => None,
    }
}

fn network_error(error: impl std::fmt::Display) -> String {
    log::warn!("ElevenLabs transport failed: {error}");
    "ELEVENLABS:network".into()
}

pub async fn transcribe_batch(
    audio: Vec<u8>,
    api_key: &str,
    language: Option<&str>,
) -> Result<String, String> {
    let file = reqwest::multipart::Part::bytes(audio)
        .file_name("recording.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;
    let mut form = reqwest::multipart::Form::new()
        .part("file", file)
        .text("model_id", "scribe_v3");
    if let Some(code) = language.filter(|value| !value.is_empty()) {
        form = form.text("language_code", code.to_string());
    }

    let response = crate::utils::shared_http_client()
        .post(BATCH_URL)
        .header("xi-api-key", api_key)
        .multipart(form)
        .send()
        .await
        .map_err(network_error)?;
    let status = response.status();
    let body = response.bytes().await.map_err(network_error)?;
    if !status.is_success() {
        return Err(http_error(status.as_u16(), &body));
    }
    batch_text(&String::from_utf8_lossy(&body)).map_err(|_| provider_error(None, None))
}

pub async fn stream_realtime<R: Runtime>(
    app: AppHandle<R>,
    api_key: &str,
    language: Option<&str>,
    mut audio: AudioChunkReceiver,
) -> Result<String, String> {
    let url = realtime_url(language)?;
    let request = cloud_stt::authorized_websocket_request(&url, "xi-api-key", api_key)?;
    let (mut socket, _) = connect_async(request).await.map_err(|error| match error {
        tokio_tungstenite::tungstenite::Error::Http(response) => http_error(
            response.status().as_u16(),
            response.body().as_deref().unwrap_or_default(),
        ),
        other => network_error(other),
    })?;
    await_session_started(&mut socket).await?;
    let mut final_text = String::new();
    let mut audio_ended = false;
    let mut pending_chunk = None;

    while !audio_ended {
        tokio::select! {
            chunk = audio.recv() => match chunk {
                Some(bytes) => {
                    if let Some(previous) = pending_chunk.replace(bytes) {
                        send_audio(&mut socket, previous, false).await?;
                    }
                }
                None => audio_ended = true,
            },
            event = cloud_stt::next_json(&mut socket, "ElevenLabs") => {
                if let Some(event) = event.map_err(network_error)? {
                    apply_event(&app, &event, &mut final_text)?;
                } else {
                    return Ok(final_text);
                }
            }
        }
    }

    let Some(last_chunk) = pending_chunk else {
        return Ok(final_text.trim().to_string());
    };
    send_audio(&mut socket, last_chunk, true).await?;
    finish_stream(&app, &mut socket, &mut final_text).await
}

async fn await_session_started<S>(socket: &mut S) -> Result<(), String>
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    loop {
        let event = timeout(
            Duration::from_secs(10),
            cloud_stt::next_json(socket, "ElevenLabs"),
        )
        .await
        .map_err(|_| network_error("session start timed out"))?
        .map_err(network_error)?
        .ok_or_else(|| network_error("closed before session_started"))?;
        match event.get("message_type").and_then(Value::as_str) {
            Some("session_started") => return Ok(()),
            _ => {
                if let Some(error) = realtime_error(&event) {
                    return Err(error);
                }
            }
        }
    }
}

fn realtime_url(language: Option<&str>) -> Result<String, String> {
    let mut url = url::Url::parse(REALTIME_URL).map_err(|e| e.to_string())?;
    {
        let mut query = url.query_pairs_mut();
        query.append_pair("model_id", "scribe_v3_live");
        query.append_pair("audio_format", "pcm_16000");
        if let Some(code) = language.filter(|value| !value.is_empty()) {
            query.append_pair("language_code", code);
        }
    }
    Ok(url.to_string())
}

fn batch_text(body: &str) -> Result<String, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|e| format!("ElevenLabs returned invalid JSON: {e}"))?;
    value
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "ElevenLabs response has no transcript text".to_string())
}

#[cfg(test)]
mod tests {
    use super::{batch_text, http_error, realtime_error, realtime_url};
    use serde_json::json;

    #[test]
    fn parses_batch_transcript() {
        assert_eq!(
            batch_text(r#"{"text":"recognized speech"}"#).unwrap(),
            "recognized speech"
        );
    }

    #[test]
    fn distinguishes_a_quota_response_from_an_invalid_key() {
        assert_eq!(
            http_error(401, br#"{"detail":{"status":"quota_exceeded"}}"#),
            "ELEVENLABS:quota"
        );
        assert_eq!(
            http_error(401, br#"{"detail":{"status":"invalid_api_key"}}"#),
            "ELEVENLABS:auth"
        );
        assert_eq!(http_error(429, b""), "ELEVENLABS:rate");
    }

    #[test]
    fn matches_realtime_quota_and_capacity_events() {
        assert_eq!(
            realtime_error(&json!({"message_type":"quota_exceeded"})).as_deref(),
            Some("ELEVENLABS:quota")
        );
        assert_eq!(
            realtime_error(&json!({"message_type":"queue_overflow"})).as_deref(),
            Some("ELEVENLABS:rate")
        );
        assert_eq!(
            realtime_error(&json!({"message_type":"resource_exhausted"})).as_deref(),
            Some("ELEVENLABS:service")
        );
        assert_eq!(
            realtime_error(&json!({"message_type":"committed_transcript"})),
            None
        );
    }

    #[test]
    fn builds_realtime_url_with_language() {
        let url = realtime_url(Some("ru")).unwrap();
        assert!(url.contains("model_id=scribe_v3_live"));
        assert!(url.contains("audio_format=pcm_16000"));
        assert!(url.contains("language_code=ru"));
    }
}

async fn send_audio<S>(socket: &mut S, bytes: Vec<u8>, commit: bool) -> Result<(), String>
where
    S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    let message = json!({
        "message_type": "input_audio_chunk",
        "audio_base_64": STANDARD.encode(bytes),
        "sample_rate": 16000,
        "commit": commit
    });
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .map_err(network_error)
}

fn apply_event<R: Runtime>(
    app: &AppHandle<R>,
    event: &Value,
    final_text: &mut String,
) -> Result<bool, String> {
    match event
        .get("message_type")
        .and_then(Value::as_str)
        .unwrap_or_default()
    {
        "partial_transcript" => {
            let text = event
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default();
            cloud_stt::emit_interim(app, &format!("{final_text}{text}"))?;
        }
        "committed_transcript" => {
            let text = event
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default();
            *final_text = crate::utils::safe_space_concatenate(final_text, text);
            cloud_stt::emit_interim(app, final_text)?;
            return Ok(true);
        }
        _ => {
            if let Some(error) = realtime_error(event) {
                return Err(error);
            }
        }
    }
    Ok(false)
}

async fn finish_stream<R: Runtime>(
    app: &AppHandle<R>,
    socket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    final_text: &mut String,
) -> Result<String, String> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match timeout(remaining, cloud_stt::next_json(socket, "ElevenLabs")).await {
            Ok(Ok(Some(event))) if apply_event(app, &event, final_text)? => break,
            Ok(Ok(Some(_))) => {}
            Ok(Ok(None)) | Err(_) => break,
            Ok(Err(error)) => return Err(network_error(error)),
        }
    }
    Ok(final_text.trim().to_string())
}
