// whisper/model_cache.rs — Whisper model lifecycle (load, cache, unload)
//
// Keeps the active WhisperContext warm during use, then releases it after
// five idle minutes to reduce memory use while the app runs in the background.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, TryLockError};
use std::time::{Duration, Instant};
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
};

use crate::state::WhisperModelType;

use super::paths::get_model_path;

// ── Cached model wrapper ────────────────────────────────────────────────────

pub(super) struct WhisperModel {
    /// Kept alive for the lifetime of `state` — WhisperState borrows the context.
    #[allow(dead_code)]
    pub(super) ctx: WhisperContext,
    /// Cached WhisperState: recreating it on every call re-initializes the
    /// Metal/Core ML backend (~seconds on each transcription). Reusing the
    /// same state across calls makes inference near-instant on repeat runs.
    pub(super) state: WhisperState,
}

static WHISPER_MODEL_SMALL: Mutex<Option<WhisperModel>> = Mutex::new(None);
static WHISPER_MODEL_MEDIUM: Mutex<Option<WhisperModel>> = Mutex::new(None);
static WHISPER_MODEL_TURBO: Mutex<Option<WhisperModel>> = Mutex::new(None);
static SMALL_LAST_USED_MS: AtomicU64 = AtomicU64::new(0);
static MEDIUM_LAST_USED_MS: AtomicU64 = AtomicU64::new(0);
static TURBO_LAST_USED_MS: AtomicU64 = AtomicU64::new(0);
static IDLE_WORKER_STARTED: AtomicBool = AtomicBool::new(false);
static PROCESS_START: OnceLock<Instant> = OnceLock::new();

const IDLE_UNLOAD_DELAY: Duration = Duration::from_secs(5 * 60);
const IDLE_WORKER_INTERVAL: Duration = Duration::from_secs(30);

/// Marks the lifetime of a transcription for the idle-unload worker.
pub(super) struct IdleUnloadGuard {
    model_type: WhisperModelType,
}

impl IdleUnloadGuard {
    pub(super) fn new(model_type: WhisperModelType) -> Self {
        ensure_idle_worker();
        last_used_ms(model_type).store(elapsed_ms(), Ordering::SeqCst);
        Self { model_type }
    }
}

impl Drop for IdleUnloadGuard {
    fn drop(&mut self) {
        last_used_ms(self.model_type).store(elapsed_ms(), Ordering::SeqCst);
    }
}

fn last_used_ms(model_type: WhisperModelType) -> &'static AtomicU64 {
    match model_type {
        WhisperModelType::Small => &SMALL_LAST_USED_MS,
        WhisperModelType::Medium => &MEDIUM_LAST_USED_MS,
        WhisperModelType::Turbo => &TURBO_LAST_USED_MS,
    }
}

fn elapsed_ms() -> u64 {
    PROCESS_START
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis()
        .min(u64::MAX as u128) as u64
}

fn ensure_idle_worker() {
    if IDLE_WORKER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    let spawn_result = std::thread::Builder::new()
        .name("whisper-idle-unload".to_string())
        .spawn(|| loop {
            std::thread::sleep(IDLE_WORKER_INTERVAL);
            unload_idle_models();
        });
    if let Err(error) = spawn_result {
        IDLE_WORKER_STARTED.store(false, Ordering::SeqCst);
        log::warn!("Could not start Whisper idle-unload worker: {error}");
    }
}

fn unload_idle_models() {
    for model_type in [
        WhisperModelType::Small,
        WhisperModelType::Medium,
        WhisperModelType::Turbo,
    ] {
        unload_if_idle(model_type);
    }
}

fn unload_if_idle(model_type: WhisperModelType) {
    let last_used = last_used_ms(model_type);
    if is_idle(last_used.load(Ordering::SeqCst)) {
        match model_mutex(model_type).try_lock() {
            Ok(mut cached_model) if is_idle(last_used.load(Ordering::SeqCst)) => {
                if cached_model.take().is_some() {
                    log::info!(
                        "Whisper model {:?} unloaded after 5 minutes idle.",
                        model_type
                    );
                }
            }
            Ok(_) | Err(TryLockError::WouldBlock) => {}
            Err(TryLockError::Poisoned(error)) => {
                log::error!("Failed to acquire model lock for idle unload: {error}");
            }
        }
    }
}

fn is_idle(last_used: u64) -> bool {
    last_used > 0 && elapsed_ms().saturating_sub(last_used) >= IDLE_UNLOAD_DELAY.as_millis() as u64
}

// ── Mutex lookup (deduplicates 3-way match) ─────────────────────────────────

/// Returns a reference to the static mutex for the given model type.
fn model_mutex(model_type: WhisperModelType) -> &'static Mutex<Option<WhisperModel>> {
    match model_type {
        WhisperModelType::Small => &WHISPER_MODEL_SMALL,
        WhisperModelType::Medium => &WHISPER_MODEL_MEDIUM,
        WhisperModelType::Turbo => &WHISPER_MODEL_TURBO,
    }
}

// ── Initialization ──────────────────────────────────────────────────────────

/// Loads a Whisper model from disk, creates the context, and pre-warms
/// Metal/GPU shaders with a 1-second silence pass.
fn init_whisper_model(model_type: WhisperModelType) -> Result<WhisperModel, String> {
    let t0 = std::time::Instant::now();
    log::info!("Loading Whisper model {:?}...", model_type);
    let model_path = get_model_path(model_type, true)?;
    log::debug!("Model path: {}", model_path);

    let mut ctx_params = WhisperContextParameters::default();
    ctx_params.use_gpu(true);
    // Flash attention is supported by ggml-metal and cuts the self-attention
    // cost on GPU. DTW timestamps are not used, so there is no conflict.
    ctx_params.flash_attn(true);
    let ctx = WhisperContext::new_with_params(&model_path, ctx_params).map_err(|e| {
        format!(
            "Whisper context creation failed: {}. Try re-downloading the model in Settings.",
            e
        )
    })?;
    log::info!(
        "Whisper model {:?} loaded in {:?} (GPU: enabled)",
        model_type,
        t0.elapsed()
    );

    // Pre-warm Metal + Core ML: create the state once (this is the expensive
    // part — it initializes backends and loads the Core ML encoder) and run a
    // 1-second silence pass to compile all GPU shaders. The same state is then
    // cached and reused for every transcription, so the warmup cost is paid
    // exactly once per model.
    log::debug!("Pre-warming Metal shaders...");
    let t_warmup = std::time::Instant::now();
    let mut state = ctx
        .create_state()
        .map_err(|e| format!("Failed to create WhisperState: {:?}", e))?;
    let params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    let silence = vec![0.0f32; 16000]; // 1 second of silence
    let _ = state.full(params, &silence);
    log::debug!("Metal pre-warmed in {:?}", t_warmup.elapsed());

    Ok(WhisperModel { ctx, state })
}

// ── Public API ──────────────────────────────────────────────────────────────

/// Returns a reference to the cached WhisperContext, loading from disk if needed.
/// Acquires the model mutex for the duration of the call.
pub(super) fn get_or_load_model(
    model_type: WhisperModelType,
) -> Result<std::sync::MutexGuard<'static, Option<WhisperModel>>, String> {
    let mutex = model_mutex(model_type);
    let mut lock = mutex.lock().unwrap_or_else(|e| {
        log::warn!("Mutex poisoned, recovering: {}", e);
        e.into_inner()
    });
    if lock.is_none() {
        log::debug!("Model not cached, loading from disk...");
        let t0 = std::time::Instant::now();
        *lock = Some(init_whisper_model(model_type)?);
        log::debug!("Model loaded in {:?}", t0.elapsed());
    } else {
        log::debug!("Model already cached (load took 0ms)");
    }
    Ok(lock)
}

/// Unloads a single model from memory, freeing GPU resources.
pub fn unload_model(model_type: WhisperModelType) {
    log::debug!("Attempting to unload model {:?}", model_type);
    let mutex = model_mutex(model_type);
    match mutex.lock() {
        Ok(mut lock) => {
            if lock.is_some() {
                *lock = None;
                log::info!("Model {:?} successfully unloaded from memory.", model_type);
            } else {
                log::debug!("Model {:?} was already unloaded.", model_type);
            }
        }
        Err(e) => {
            log::error!(
                "Failed to acquire lock to unload model {:?}: {}",
                model_type,
                e
            );
        }
    }
}

/// Unloads all cached models from memory.
#[allow(dead_code)]
pub fn unload_all_models() {
    unload_model(WhisperModelType::Small);
    unload_model(WhisperModelType::Medium);
    unload_model(WhisperModelType::Turbo);
}
