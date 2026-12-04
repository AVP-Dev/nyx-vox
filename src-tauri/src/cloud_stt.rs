use crate::state::AudioBuffer;
use futures_util::StreamExt;
use serde_json::Value;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use tauri::{AppHandle, Emitter, Runtime};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::{
    client::IntoClientRequest,
    http::{HeaderName, HeaderValue, Request},
    Message,
};

pub type AudioChunkReceiver = mpsc::Receiver<Vec<u8>>;

pub async fn pipe_audio_chunks(
    source: Arc<Mutex<AudioBuffer>>,
    recording_flag: Arc<AtomicBool>,
    sender: mpsc::Sender<Vec<u8>>,
) -> Result<(), String> {
    let mut copied_len = 0usize;
    let mut stopped_empty_ticks = 0u8;
    // Phase-continuous resampling: resampling each delta independently produced
    // a phase jump at every 80 ms boundary in the audio sent to the provider.
    let mut resampler = crate::utils::StreamingResampler::new(0, 16_000);

    loop {
        let (delta, sample_rate) = {
            let lock = source.lock().map_err(|e| e.to_string())?;
            let sample_rate = lock.sample_rate;
            let delta = if sample_rate == 0 {
                Vec::new()
            } else {
                crate::utils::copy_audio_delta(&lock.samples, &mut copied_len)
            };
            (delta, sample_rate)
        };

        if delta.is_empty() {
            if !recording_flag.load(Ordering::SeqCst) {
                stopped_empty_ticks += 1;
                if stopped_empty_ticks >= 2 {
                    return Ok(());
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            continue;
        }

        stopped_empty_ticks = 0;
        if resampler.source_rate() == 0 {
            resampler = crate::utils::StreamingResampler::new(sample_rate, 16_000);
        }
        let resampled = resampler.process(&delta);
        let pcm = crate::utils::samples_to_i16_pcm(&resampled);

        sender
            .send(pcm)
            .await
            .map_err(|_| "Cloud STT session closed".to_string())?;
    }
}

pub fn emit_interim<R: Runtime>(app: &AppHandle<R>, text: &str) -> Result<(), String> {
    app.emit("interim-transcription", text)
        .map_err(|e| format!("Не удалось отправить промежуточную транскрипцию в интерфейс: {e}"))
}

pub fn response_error(provider: &str, status: reqwest::StatusCode, body: &str) -> String {
    let detail = body.trim();
    let detail = if detail.is_empty() {
        "без описания ошибки"
    } else {
        detail
    };
    format!("{provider}: HTTP {status}: {detail}")
}

pub fn authorized_websocket_request(
    url: &str,
    header: &'static str,
    value: &str,
) -> Result<Request<()>, String> {
    let mut request = url
        .into_client_request()
        .map_err(|e| format!("WebSocket URL: {e}"))?;
    let name = HeaderName::from_static(header);
    let value = HeaderValue::from_str(value).map_err(|e| format!("WebSocket auth header: {e}"))?;
    request.headers_mut().insert(name, value);
    Ok(request)
}

pub async fn next_json<S>(stream: &mut S, provider: &str) -> Result<Option<Value>, String>
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    while let Some(frame) = stream.next().await {
        let frame = frame.map_err(|e| format!("{provider} WebSocket: {e}"))?;
        if let Message::Text(text) = frame {
            let value = serde_json::from_str(&text)
                .map_err(|e| format!("{provider}: invalid JSON response: {e}"))?;
            return Ok(Some(value));
        }
    }
    Ok(None)
}
