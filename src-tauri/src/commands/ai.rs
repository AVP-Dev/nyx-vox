use crate::ai_provider;
use crate::deepseek;
use crate::keys;
use crate::qwen;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn refine_transcription(
    _app: AppHandle,
    text: String,
    service: keys::Service,
    instruction: Option<String>,
    api_keys: State<'_, keys::ApiKeys>,
) -> Result<String, String> {
    let key = api_keys
        .0
        .lock()
        .map_err(|e| e.to_string())?
        .get(&service)
        .cloned()
        .flatten();
    let key = key.ok_or_else(|| format!("API key for {:?} not found", service))?;

    refine_with_provider(_app, text, service, key, instruction).await
}

pub(super) async fn refine_with_provider(
    app: AppHandle,
    text: String,
    service: keys::Service,
    key: String,
    instruction: Option<String>,
) -> Result<String, String> {
    let input = text.clone();
    let formatted = match service {
        keys::Service::Gemini => ai_provider::gemini_refine_text(app, text, key, instruction).await,
        keys::Service::Deepseek => deepseek::refine_text(app, text, key, instruction).await,
        keys::Service::Groq => ai_provider::groq_refine_text(app, text, key, instruction).await,
        keys::Service::Qwen => qwen::refine_text(app, text, key, instruction).await,
        keys::Service::Gigachat => crate::gigachat::refine_text(app, text, key, instruction).await,
        _ => Err("Unsupported service".to_string()),
    }?;
    crate::transcript_text::verify_refinement(&input, formatted)
}
