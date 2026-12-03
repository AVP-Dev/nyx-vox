use serde::{Deserialize, Serialize};
use std::sync::{atomic::AtomicBool, Arc, Mutex};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum WhisperModelType {
    #[default]
    Small,
    Medium,
    Turbo,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum FormattingStyle {
    #[default]
    Casual,
    Professional,
}

// ── Shared audio buffer (used by Deepgram, Groq, Gemini) ─────────────────
#[derive(Default)]
pub struct AudioBuffer {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
}

// ── Shared state types ────────────────────────────────────────────────────────
#[derive(Default)]
pub struct DidPauseMedia(pub AtomicBool);

#[derive(Default)]
pub struct WhisperDownloadFlag(pub Arc<AtomicBool>);

#[derive(Default)]
pub struct WhisperDownloadPaused(pub Arc<AtomicBool>);

#[derive(Default)]
pub struct WhisperDownloadCancelled(pub Arc<AtomicBool>);

#[derive(Default)]
pub struct ProcessingFlag(pub Arc<AtomicBool>);

#[derive(Default)]
pub struct RecordingFlag(pub Arc<AtomicBool>);

// Active STT mode used for the current recording session.
// This can differ from configured SttMode when runtime fallback is applied.
pub struct ActiveSttMode(pub Mutex<String>);

/// Join handle for the current provider-owned cloud STT stream, when active.
pub type CloudSttJoinHandle = Arc<Mutex<Option<tokio::task::JoinHandle<Result<String, String>>>>>;

#[derive(Clone)]
pub struct CloudSttTask(pub CloudSttJoinHandle);

impl Default for CloudSttTask {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(None)))
    }
}

// STT provider identifier persisted in settings.json.
pub struct SttMode(pub Mutex<String>);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AzureSpeechConfig {
    pub endpoint: String,
    pub deployment: String,
}

pub struct AzureSpeechSettings(pub Mutex<AzureSpeechConfig>);

impl Default for AzureSpeechSettings {
    fn default() -> Self {
        Self(Mutex::new(AzureSpeechConfig::default()))
    }
}

pub struct WhisperModel(pub Mutex<WhisperModelType>);

// Auto-Pause Media flag
pub struct AutoPause(pub Mutex<bool>);

// Auto-Paste flag
pub struct AutoPaste(pub Mutex<bool>);

// Noise Gate Threshold
pub struct NoiseGateThreshold(pub Mutex<f32>);

pub(crate) const DEFAULT_NOISE_GATE: f32 = 0.008;

impl Default for NoiseGateThreshold {
    fn default() -> Self {
        Self(Mutex::new(DEFAULT_NOISE_GATE))
    }
}

// Audio Gain multiplier (1.0-5.0, default 1.0)
pub struct AudioGain(pub Mutex<f32>);

// Always-on-top flag
pub struct AlwaysOnTop(pub Mutex<bool>);

// Target application info (Name, Bundle ID)
pub struct TargetApp(pub Mutex<(String, String)>);

// APP Language ("ru" or "en")
pub struct AppLanguage(pub Mutex<String>);

// Formatting mode ("none", "gemini", "deepseek")
pub struct FormattingMode(pub Mutex<String>);

// Formatting style ("casual", "professional")
pub struct FormattingStyleState(pub Mutex<FormattingStyle>);

// Enigo instance (cached to avoid IOHID initialization delay on every call)
#[allow(dead_code)]
pub struct EnigoWrapper(pub enigo::Enigo);

#[allow(dead_code)]
pub struct EnigoState(pub Arc<Mutex<EnigoWrapper>>);

// Semaphore to limit concurrent AI API calls
pub struct AiSemaphore(pub tokio::sync::Semaphore);

// VAD Silence Auto-Stop enabled flag
pub struct VadAutoStop(pub Mutex<bool>);

// VAD Silence Timeout in seconds (3.0 - 15.0s, default 7.0s)
pub struct VadSilenceTimeout(pub Mutex<f32>);

// Custom Model Names (map of slot/service -> custom model identifier)
pub struct CustomModels(pub Mutex<std::collections::HashMap<String, String>>);
