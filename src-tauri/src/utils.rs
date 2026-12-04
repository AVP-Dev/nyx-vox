pub fn is_media_playing() -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::process::Command;

        let music_playing = Command::new("osascript")
            .arg("-e")
            .arg("if application \"Music\" is running then tell application \"Music\" to get player state is playing")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true")
            .unwrap_or(false);
        if music_playing {
            return true;
        }

        let spotify_playing = Command::new("osascript")
            .arg("-e")
            .arg("if application \"Spotify\" is running then tell application \"Spotify\" to get player state is playing")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "true")
            .unwrap_or(false);
        if spotify_playing {
            return true;
        }

        let pmset_output = Command::new("pmset").arg("-g").arg("assertions").output();

        if let Ok(output) = pmset_output {
            let s = String::from_utf8_lossy(&output.stdout);
            if s.contains("Playing audio") {
                return true;
            }
            if s.contains("audio-out") && s.contains("coreaudiod") {
                return true;
            }
        }

        false
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn system_media_control(cmd: i32) {
    #[cfg(target_os = "macos")]
    {
        use libc::{c_int, c_void};
        use std::ptr;

        unsafe {
            let handle = libc::dlopen(
                c"/System/Library/PrivateFrameworks/MediaRemote.framework/MediaRemote".as_ptr(),
                libc::RTLD_NOW,
            );
            if !handle.is_null() {
                let sym = libc::dlsym(handle, c"MRMediaRemoteSendCommand".as_ptr());
                if !sym.is_null() {
                    let func: extern "C" fn(c_int, *const c_void) -> bool =
                        std::mem::transmute(sym);
                    func(cmd, ptr::null());
                }
                libc::dlclose(handle);
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        let _ = cmd;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            keybd_event, KEYEVENTF_KEYUP, VK_MEDIA_PLAY_PAUSE,
        };
        unsafe {
            keybd_event(VK_MEDIA_PLAY_PAUSE as u8, 0, 0, 0);
            std::thread::sleep(std::time::Duration::from_millis(10));
            keybd_event(VK_MEDIA_PLAY_PAUSE as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = cmd;
    }
}

/// Tail padding every stop path waits before clearing the recording flag, so
/// the capture callback can append the decay of the final word. All engines
/// must use the same value: per-engine padding (0–150 ms) made the stop cut a
/// different amount of speech depending on the selected STT provider.
pub const AUDIO_TAIL_PADDING_MS: u64 = 150;

/// Resamples to 16 kHz with linear interpolation.
///
/// Guards a zero rate (BE-11): with `from_rate == 0` the ratio collapses to 0.0,
/// `out_len` saturates to `usize::MAX` and `Vec::with_capacity` panics with
/// "capacity overflow". A zero rate means the capture device never reported a
/// format, so there is nothing to resample — return an empty slice rather than
/// aborting the process from an audio path.
pub fn resample_to_16k(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if samples.is_empty() || from_rate == 0 || to_rate == 0 {
        return Vec::new();
    }
    if from_rate == to_rate {
        return samples.to_vec();
    }
    let ratio = from_rate as f64 / to_rate as f64;
    let out_len = (samples.len() as f64 / ratio) as usize;
    let mut result = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos as usize;
        let frac = src_pos - idx as f64;
        if idx + 1 < samples.len() {
            let s = samples[idx] as f64 + (samples[idx + 1] as f64 - samples[idx] as f64) * frac;
            result.push(s as f32);
        } else if idx < samples.len() {
            result.push(samples[idx]);
        }
    }
    result
}

/// Stateless per-call resampling re-introduces a phase discontinuity at every
/// delta boundary (each tick restarts at source index 0), which real-time
/// providers receive as periodic waveform jumps. `StreamingResampler` keeps the
/// fractional read cursor across ticks, producing one continuous output stream
/// identical to resampling the full recording in a single pass.
pub struct StreamingResampler {
    from_rate: u32,
    to_rate: u32,
    /// Position in "samples since stream start" of the next output, relative
    /// to the START of the current delta. Invariant: `0.0 <= phase < 1.0`
    /// measured against the previous delta's last sample: `phase` is the
    /// leftover distance beyond the samples consumed so far.
    phase: f64,
    /// Last sample of the previous delta: the left partner for an output
    /// anchored on the current delta's first samples.
    pending: Option<f32>,
}

impl StreamingResampler {
    pub fn new(from_rate: u32, to_rate: u32) -> Self {
        Self {
            from_rate,
            to_rate,
            phase: 0.0,
            pending: None,
        }
    }

    pub fn source_rate(&self) -> u32 {
        self.from_rate
    }

    /// Resamples one delta and advances the internal phase. Output equals
    /// `resample_to_16k` on the concatenation of all deltas.
    pub fn process(&mut self, samples: &[f32]) -> Vec<f32> {
        if samples.is_empty() || self.from_rate == 0 || self.to_rate == 0 {
            return Vec::new();
        }
        if self.from_rate == self.to_rate {
            return samples.to_vec();
        }
        let ratio = self.from_rate as f64 / self.to_rate as f64;
        // Extended view: [pending, samples...] = extended[0..=len]. Output i of
        // the whole stream sits at extended index `phase + i*ratio`; it needs
        // partners `floor(idx)` and `floor(idx)+1` inside the extended window.
        let mut pos = self.phase;
        let mut result = Vec::with_capacity((samples.len() as f64 / ratio) as usize);
        loop {
            let idx = pos as i64; // index in extended space
            let frac = pos - idx as f64;
            let left = if idx < 0 {
                match self.pending {
                    Some(p) if idx == -1 => p,
                    _ => break,
                }
            } else {
                match samples.get(idx as usize) {
                    Some(&s) => s,
                    None => break,
                }
            };
            let right = if idx + 1 < 0 {
                break;
            } else {
                match samples.get((idx + 1) as usize) {
                    Some(&s) => s,
                    None => break,
                }
            };
            result.push((left as f64 + (right - left) as f64 * frac) as f32);
            pos += ratio;
        }
        self.phase = pos - samples.len() as f64;
        self.pending = samples.last().copied();
        result
    }
}

/// Copies only the samples appended since `*copied_len` and advances the cursor.
///
/// The interim STT workers used to clone the ENTIRE recording buffer while holding
/// the same `std::sync::Mutex` that the cpal real-time callback takes to append
/// samples (BE-1). At 48 kHz a three-minute recording is a 34 MB memcpy per tick,
/// which blocks the audio thread long enough to drop samples. Copying only the
/// delta makes the lock hold time proportional to one tick of audio instead of to
/// the whole session, while the caller still gets the full recording by
/// accumulating the deltas outside the lock.
///
/// `copied_len` belongs to the calling worker alone, so no shared state is added to
/// the audio structs. A buffer that shrank since the last tick (cleared on stop,
/// or a restarted session) makes the cursor meaningless, so it rewinds to the
/// beginning instead of slicing out of range or skipping the first samples of the
/// new audio.
pub fn copy_audio_delta(samples: &[f32], copied_len: &mut usize) -> Vec<f32> {
    if *copied_len > samples.len() {
        *copied_len = 0;
    }
    if *copied_len == samples.len() {
        return Vec::new();
    }
    let delta = samples[*copied_len..].to_vec();
    *copied_len = samples.len();
    delta
}

/// Truncates `text` to at most `max_bytes` bytes without ever splitting a UTF-8
/// character, preferring to cut at the last space so a word stays whole.
///
/// `&text[..max_bytes]` panics when the index lands inside a multi-byte character
/// (BE-7). `is_char_boundary` only ever walks back a few bytes for UTF-8, so the
/// loop is bounded and cannot run away.
pub fn truncate_utf8_at_word(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut end = max_bytes.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let truncated = &text[..end];
    match truncated.rfind(' ') {
        Some(pos) => truncated[..pos].trim_end().to_string(),
        None => truncated.to_string(),
    }
}

/// Returns a shared, pooled reqwest Client with Keep-Alive and TLS session caching.
pub fn shared_http_client() -> &'static reqwest::Client {
    use std::sync::OnceLock;
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(8))
            .timeout(std::time::Duration::from_secs(45))
            .pool_idle_timeout(std::time::Duration::from_secs(90))
            .tcp_keepalive(std::time::Duration::from_secs(60))
            .build()
            .expect("Failed to build shared HTTP client")
    })
}

/// Convert float samples to 16-bit mono WAV bytes in memory.
pub fn samples_to_wav(samples: &[f32], sample_rate: u32) -> Result<Vec<u8>, String> {
    use std::io::Cursor;

    let mut wav_cursor = Cursor::new(Vec::new());
    {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(&mut wav_cursor, spec)
            .map_err(|e| format!("WavWriter error: {}", e))?;

        for &sample in samples {
            let val: f32 = sample * 32767.0;
            let amplitude = val.clamp(-32768.0, 32767.0) as i16;
            writer
                .write_sample(amplitude)
                .map_err(|e| format!("Write sample error: {}", e))?;
        }
        writer
            .finalize()
            .map_err(|e| format!("Wav finalize error: {}", e))?;
    }
    let wav_data = wav_cursor.into_inner();
    if wav_data.is_empty() {
        return Err("WAV data empty".to_string());
    }
    Ok(wav_data)
}

/// Convert float samples [-1.0, 1.0] to raw 16-bit little-endian PCM bytes.
pub fn samples_to_i16_pcm(samples: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for &sample in samples {
        let val = sample * 32767.0;
        let amplitude = val.clamp(-32768.0, 32767.0) as i16;
        bytes.extend_from_slice(&amplitude.to_le_bytes());
    }
    bytes
}

pub fn get_frontmost_app_info() -> (String, String) {
    #[cfg(target_os = "macos")]
    {
        // In-process AppKit instead of fork/exec of osascript (BE-9).
        //
        // The previous implementation walked every on-screen window through
        // CGWindowListCopyWindowInfo and then spawned an `osascript` process per
        // call to resolve the bundle id. This function runs on every hotkey press
        // and every 2 s while the overlay is visible, so each call paid a process
        // spawn plus an AppleScript round trip. NSWorkspace.frontmostApplication is
        // an O(1) message send inside the process.
        //
        // Behaviour that callers depend on is preserved: our own app is reported as
        // ("Unknown", "Unknown"), because when NYX Vox is frontmost the application
        // the user was actually typing in sits behind it and cannot be recovered
        // cheaply. Every caller already treats "Unknown" as "no target".
        use objc2_app_kit::NSWorkspace;

        let workspace = NSWorkspace::sharedWorkspace();
        let Some(frontmost) = workspace.frontmostApplication() else {
            return ("Unknown".to_string(), "Unknown".to_string());
        };

        let name = frontmost
            .localizedName()
            .map(|n| n.to_string())
            .unwrap_or_default();
        let is_own_app = name.is_empty()
            || name.eq_ignore_ascii_case("NYX Vox")
            || name.eq_ignore_ascii_case("app");
        if is_own_app {
            return ("Unknown".to_string(), "Unknown".to_string());
        }

        let bundle_id = frontmost
            .bundleIdentifier()
            .map(|b| b.to_string())
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| "Unknown".to_string());

        // Tail expression of this `#[cfg]` block. Because the macOS branch is the only
        // one compiled on macOS, the block *is* the function's tail expression
        // there, so no `return` is needed — and using one would make the
        // ("Unknown", "Unknown") fallback below unreachable on macOS.
        (name, bundle_id)
    }
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId,
        };

        unsafe {
            let hwnd = GetForegroundWindow();
            if (hwnd as isize) != 0 {
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if pid != 0 {
                    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if (handle as isize) != 0 {
                        let mut buf = [0u16; 1024];
                        let mut size = buf.len() as u32;
                        let success =
                            QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size);
                        CloseHandle(handle);
                        if success != 0 && size > 0 {
                            let path_str = String::from_utf16_lossy(&buf[..size as usize]);
                            let path = std::path::Path::new(&path_str);
                            let exe_name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("")
                                .to_string();
                            if !exe_name.is_empty()
                                && !exe_name.eq_ignore_ascii_case("NYX Vox.exe")
                                && !exe_name.eq_ignore_ascii_case("app.exe")
                                && !exe_name.eq_ignore_ascii_case("nyx-vox.exe")
                            {
                                return (exe_name.clone(), exe_name);
                            }
                        }
                    }
                }
            }
        }
    }
    // Reached on Windows and on unsupported platforms. On macOS the `#[cfg]`
    // block above is the function's tail expression, so this line is not part
    // of that build and is not flagged as unreachable there.
    #[cfg(not(target_os = "macos"))]
    ("Unknown".to_string(), "Unknown".to_string())
}

pub fn remove_hallucinations(text: &str) -> String {
    use regex::Regex;
    use std::sync::OnceLock;

    static RE_SPACES: OnceLock<Regex> = OnceLock::new();
    let re_spaces = RE_SPACES.get_or_init(|| Regex::new(r"\s+").unwrap());

    let patterns = [
        "DimaTorzok",
        "Dima Torzok",
        "Hoje pursui",
        "Não mais",
        "uvoir",
        "pursui",
        "тебя отдаю code",
        "увидеть şunu с",
        "Today pursui",
        "Subtitles by",
        "Amara.org",
        "amara.org",
        "продолжение следует",
        "Продолжение следует",
        "to be continued",
        "Спасибо за просмотр",
        "спасибо за просмотр",
        "Подписывайтесь на канал",
        "подписывайтесь на канал",
        "редактор субтитров",
        "автор субтитров",
        "translated by",
        "Translated by",
        "Transcribed by",
        "end of transcript",
        "transcript end",
        "конец записи",
    ];

    static HALLUCINATION_RES: OnceLock<Vec<Regex>> = OnceLock::new();
    let res = HALLUCINATION_RES.get_or_init(|| {
        patterns
            .iter()
            .filter_map(|p| Regex::new(&format!(r"(?i)\b{}\b", regex::escape(p))).ok())
            .collect()
    });

    // Special music phrase hallucinations: "Музыка, которая тут была...", "[музыка]", "(музыка)"
    static RE_MUSIC_COMPLEX: OnceLock<Regex> = OnceLock::new();
    let re_music = RE_MUSIC_COMPLEX.get_or_init(|| {
        Regex::new(r"(?i)(?:\[(?:музыка|тишина|аплодисменты|смех)\]|\((?:музыка|тишина)\)|музыка,\s*которая\s+тут\s+была[^\.\?!]*[\.\?!]?|звучит\s+мелодия[^\.\?!]*[\.\?!]?)").unwrap()
    });

    let mut cleaned = text.to_string();
    cleaned = re_music.replace_all(&cleaned, "").to_string();
    for re in res {
        cleaned = re.replace_all(&cleaned, "").to_string();
    }
    re_spaces.replace_all(cleaned.trim(), " ").to_string()
}

/// Trims leading and trailing silence from audio samples based on RMS threshold,
/// keeping generous padding (350ms pre / 400ms post) to ensure consonants and trailing
/// word endings are never clipped.
pub fn trim_silence(samples: &[f32], threshold: f32, sample_rate: u32) -> &[f32] {
    if samples.is_empty() {
        return samples;
    }
    let frame_size = (sample_rate / 50).max(160) as usize; // 20ms frames
                                                           // 350ms pre-speech padding prevents clipping initial unvoiced plosive/fricative consonants
    let pre_pad_samples = (sample_rate as usize * 350) / 1000;
    // 400ms post-speech padding ensures quiet word endings and fading vowels are fully preserved
    let post_pad_samples = (sample_rate as usize * 400) / 1000;

    let boundary_threshold = (threshold * 0.65).max(0.0010);

    let mut start_idx = 0;
    for chunk_start in (0..samples.len()).step_by(frame_size) {
        let chunk_end = (chunk_start + frame_size).min(samples.len());
        let frame = &samples[chunk_start..chunk_end];
        let rms = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt();
        if rms >= boundary_threshold {
            start_idx = chunk_start.saturating_sub(pre_pad_samples);
            break;
        }
    }

    let mut end_idx = samples.len();
    for chunk_start in (0..samples.len()).step_by(frame_size).rev() {
        let chunk_end = (chunk_start + frame_size).min(samples.len());
        let frame = &samples[chunk_start..chunk_end];
        let rms = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt();
        if rms >= boundary_threshold {
            end_idx = (chunk_end + post_pad_samples).min(samples.len());
            break;
        }
    }

    if start_idx >= end_idx {
        return &[];
    }

    &samples[start_idx..end_idx]
}

/// Collapses characters repeated 3 or more times consecutively in words
/// (e.g. "тооо" -> "то", "Иии" -> "И", "возможнооо" -> "возможно", "яяя" -> "я", "ввввв" -> "в", "soooo" -> "so")
/// while keeping standard double letters like "длинный", "see", "too".
pub fn collapse_elongated_chars(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        let mut count = 1;
        while let Some(&next_c) = chars.peek() {
            let same_char =
                next_c == c || (c.is_alphabetic() && next_c.to_lowercase().eq(c.to_lowercase()));
            if same_char && c.is_alphabetic() {
                count += 1;
                chars.next();
            } else {
                break;
            }
        }
        if count >= 3 {
            result.push(c);
        } else if count == 2 {
            result.push(c);
            result.push(c);
        } else {
            result.push(c);
        }
    }
    result
}

/// Collapses hyphenated stutter syllables like "ф-форматер" -> "форматер",
/// "в-в-в-вид" -> "вид", "«в-в-в-вид»" -> "«вид»", "w-w-what" -> "what"
/// while preserving genuine hyphenated words like "по-русски", "из-за", "что-то".
pub fn collapse_hyphenated_stutters(text: &str) -> String {
    let mut result = Vec::new();

    for token in text.split_whitespace() {
        if !token.contains('-') && !token.contains('—') && !token.contains('–') {
            result.push(token.to_string());
            continue;
        }

        let leading_punct_end = token
            .find(|c: char| c.is_alphanumeric() || c == '-')
            .unwrap_or(0);
        let trailing_punct_start = token
            .rfind(|c: char| c.is_alphanumeric() || c == '-')
            .map(|i| {
                let next = token[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(0);
                i + next
            })
            .unwrap_or(token.len());

        let leading = &token[..leading_punct_end];
        let trailing = &token[trailing_punct_start..];
        let core = &token[leading_punct_end..trailing_punct_start];

        let parts: Vec<&str> = core
            .split(['-', '—', '–'])
            .filter(|p| !p.is_empty())
            .collect();
        if parts.len() < 2 {
            result.push(token.to_string());
            continue;
        }

        let last_part = parts[parts.len() - 1];
        let last_lower = last_part.to_lowercase();

        let is_stutter = parts[..parts.len() - 1].iter().all(|&p| {
            let p_lower = p.to_lowercase();
            !p_lower.is_empty()
                && last_lower.starts_with(&p_lower)
                && p_lower.chars().count() < last_lower.chars().count()
        });

        if is_stutter {
            result.push(format!("{}{}{}", leading, last_part, trailing));
        } else {
            result.push(token.to_string());
        }
    }

    result.join(" ")
}

/// Cleans pause artifacts, double dashes between words ("как-- что" -> "как что"),
/// stray dashes attached to lone letters ("-м," -> "м,"), and double commas.
pub fn clean_punctuation_artifacts(text: &str) -> String {
    let mut cleaned = text.to_string();
    for pat in ["--", "——", "––", "- -", "— —"] {
        while cleaned.contains(pat) {
            cleaned = cleaned.replace(pat, " ");
        }
    }

    let mut words: Vec<String> = Vec::new();
    for word in cleaned.split_whitespace() {
        let w = if word.starts_with('-')
            && word.chars().count() > 1
            && word[1..].starts_with(|c: char| c.is_alphabetic())
        {
            &word[1..]
        } else {
            word
        };
        words.push(w.to_string());
    }
    cleaned = words.join(" ");

    while cleaned.contains(",,") {
        cleaned = cleaned.replace(",,", ",");
    }
    while cleaned.contains(", .") || cleaned.contains(",.") {
        cleaned = cleaned.replace(", .", ".").replace(",.", ".");
    }
    while cleaned.contains(" ,") {
        cleaned = cleaned.replace(" ,", ",");
    }

    cleaned
}

pub fn clean_repetitive_phrases(text: &str) -> String {
    use regex::Regex;
    use std::sync::OnceLock;

    static RE_PREFIX: OnceLock<Regex> = OnceLock::new();
    static RE_PARASITES: OnceLock<Regex> = OnceLock::new();
    static RE_STUTTER: OnceLock<Regex> = OnceLock::new();

    let re_prefix =
        RE_PREFIX.get_or_init(|| Regex::new(r"(?i)([а-яёa-z])\s*-\s+([а-яёa-z])").unwrap());
    // Longer hesitation/filler sounds: "э-э-э", "а-а", "у-у", "м-м-м"
    let re_parasites =
        RE_PARASITES.get_or_init(|| Regex::new(r"(?i)\b(аа+|ээ+|мм+)\b[\s,\.]*").unwrap());
    // Stuttered syllables joined with hyphens: "э-э", "а-а-а", "у-у", "м-м", "э-э-э-э".
    // (regex crate has no backreferences, so enumerate the common cases)
    let re_stutter = RE_STUTTER.get_or_init(|| {
        Regex::new(r"(?i)\b(?:э(?:-э)+|а(?:-а)+|у(?:-у)+|м(?:-м)+|и(?:-и)+|о(?:-о)+)\b[\s,\.]*")
            .unwrap()
    });

    let text = remove_hallucinations(text);
    // 1. Collapse letter prolongations across words ("тооо" -> "то", "Иии" -> "И", "ввввв" -> "в")
    let text = collapse_elongated_chars(&text);
    // 2. Collapse hyphenated stutters ("ф-форматер" -> "форматер", "«в-в-в-вид»" -> "«вид»")
    let text = collapse_hyphenated_stutters(&text);
    // 3. Clean pause dashes and punctuation artifacts ("как-- что" -> "как что", "-м," -> "м,")
    let text = clean_punctuation_artifacts(&text);

    let text = re_prefix.replace_all(&text, "$1 $2").to_string();
    let text = re_parasites.replace_all(&text, " ").to_string();
    let text = re_stutter.replace_all(&text, " ").to_string();

    let raw_words: Vec<&str> = text.split_whitespace().collect();
    if raw_words.is_empty() {
        return text.to_string();
    }

    let mut filtered_words: Vec<&str> = Vec::with_capacity(raw_words.len());
    for i in 0..raw_words.len() {
        let prev_exists = i > 0;
        let next_exists = i + 1 < raw_words.len();
        if (prev_exists || next_exists) && is_lone_filler(raw_words[i]) {
            continue;
        }
        filtered_words.push(raw_words[i]);
    }

    let mut current_words: Vec<String> = filtered_words.iter().map(|s| s.to_string()).collect();
    for _ in 0..3 {
        let refs: Vec<&str> = current_words.iter().map(|s| s.as_str()).collect();
        let next = collapse_ngram_repetitions(&refs);
        if next.len() == current_words.len() {
            break;
        }
        current_words = next;
    }

    current_words.join(" ")
}

fn is_dictated_number(token: &str) -> bool {
    token.chars().any(|ch| ch.is_numeric())
        || matches!(
            token,
            "ноль"
                | "нуль"
                | "один"
                | "одна"
                | "два"
                | "две"
                | "три"
                | "четыре"
                | "пять"
                | "шесть"
                | "семь"
                | "восемь"
                | "девять"
                | "десять"
                | "zero"
                | "one"
                | "two"
                | "three"
                | "four"
                | "five"
                | "six"
                | "seven"
                | "eight"
                | "nine"
                | "ten"
        )
}

/// Collapses repeating n-grams (1 to 8 words) that repeat 2 or more times consecutively.
/// Example: "в принципе, в принципе, в принципе..." -> "в принципе."
/// Example: "hello hello" -> "hello"
pub fn collapse_ngram_repetitions(words: &[&str]) -> Vec<String> {
    if words.is_empty() {
        return Vec::new();
    }

    let norm: Vec<String> = words
        .iter()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .collect();

    let mut result: Vec<String> = Vec::new();
    let mut i = 0;
    let n = words.len();

    while i < n {
        let max_l = 8.min((n - i) / 2);
        let mut best_l = 0;
        let mut best_repeats = 0;

        for l in 1..=max_l {
            if norm[i..i + l].iter().all(|s| s.is_empty()) {
                continue;
            }

            let pattern = &norm[i..i + l];
            if pattern.iter().any(|token| is_dictated_number(token)) {
                break;
            }
            let mut count = 1;
            while i + (count + 1) * l <= n {
                let candidate = &norm[i + count * l..i + (count + 1) * l];
                if candidate == pattern {
                    count += 1;
                } else {
                    break;
                }
            }

            if count >= 2 {
                best_l = l;
                best_repeats = count;
                break;
            }
        }

        if best_l > 0 {
            let last_word_idx = i + best_repeats * best_l - 1;
            let last_word = words[last_word_idx];
            let ending_punct = last_word
                .chars()
                .last()
                .filter(|c| matches!(c, '.' | '!' | '?' | '…'));

            for (offset, word) in words[i..i + best_l].iter().enumerate() {
                if offset == best_l - 1 {
                    if let Some(punct) = ending_punct {
                        let trimmed = word.trim_end_matches([',', ';', ':', ' ']);
                        if !trimmed.ends_with(['.', '!', '?', '…']) {
                            result.push(format!("{}{}", trimmed, punct));
                        } else {
                            result.push(word.to_string());
                        }
                    } else if i + best_repeats * best_l == n {
                        let trimmed = word.trim_end_matches([',', ';', ':', ' ']);
                        result.push(trimmed.to_string());
                    } else {
                        result.push(word.to_string());
                    }
                } else {
                    result.push(word.to_string());
                }
            }
            i += best_repeats * best_l;
        } else {
            result.push(words[i].to_string());
            i += 1;
        }
    }

    result
}

/// A standalone hesitation sound: "э", "ээ", "эээ", "м", "мм", "ммм", "гм", "хм", "uh", "um", "er", "ah", "hmm".
/// Russian prepositions and conjunctions ("и", "а", "у", "о", "к", "в", "с", "я") must NEVER be dropped!
fn is_lone_filler(word: &str) -> bool {
    let lower = word.to_lowercase();
    let trimmed = lower.trim_matches(|c: char| !c.is_alphabetic());
    if trimmed.is_empty() {
        return false;
    }
    matches!(
        trimmed,
        "э" | "ээ"
            | "эээ"
            | "м"
            | "мм"
            | "ммм"
            | "гм"
            | "хм"
            | "uh"
            | "um"
            | "er"
            | "ah"
            | "hmm"
    )
}

/// A ring buffer for maintaining pre-speech audio samples (e.g. 250–300 ms).
/// Ensures that unvoiced plosive and fricative consonants at the beginning
/// of phrases are not clipped when speech detection triggers.
#[derive(Debug, Clone)]
pub struct PreSpeechRingBuffer {
    buffer: Vec<f32>,
    capacity: usize,
    write_pos: usize,
    is_full: bool,
}

impl PreSpeechRingBuffer {
    /// Creates a buffer for the given duration in milliseconds at the target sample rate.
    pub fn new(duration_ms: u32, sample_rate: u32) -> Self {
        let capacity = ((sample_rate as usize * duration_ms as usize) / 1000).max(1);
        Self {
            buffer: vec![0.0; capacity],
            capacity,
            write_pos: 0,
            is_full: false,
        }
    }

    /// Pushes a slice of audio samples into the ring buffer.
    pub fn push(&mut self, samples: &[f32]) {
        for &sample in samples {
            self.buffer[self.write_pos] = sample;
            self.write_pos = (self.write_pos + 1) % self.capacity;
            if self.write_pos == 0 {
                self.is_full = true;
            }
        }
    }

    /// Extracts all buffered pre-speech samples in chronological order.
    pub fn extract(&self) -> Vec<f32> {
        if !self.is_full {
            self.buffer[..self.write_pos].to_vec()
        } else {
            let mut result = Vec::with_capacity(self.capacity);
            result.extend_from_slice(&self.buffer[self.write_pos..]);
            result.extend_from_slice(&self.buffer[..self.write_pos]);
            result
        }
    }

    /// Resets the ring buffer.
    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.write_pos = 0;
        self.is_full = false;
    }
}

/// A robust Voice Activity Detection (VAD) tracker.
#[derive(Debug, Clone)]
pub struct VadTracker {
    pub speech_started: bool,
    pub speech_start_time: Option<std::time::Instant>,
    pub last_speech_time: Option<std::time::Instant>,
    pub smoothed_rms: f32,
    pub noise_floor: f32,
}

impl Default for VadTracker {
    fn default() -> Self {
        Self {
            speech_started: false,
            speech_start_time: None,
            last_speech_time: None,
            smoothed_rms: 0.0,
            noise_floor: 0.001,
        }
    }
}

impl VadTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds a new audio buffer and returns `true` ONLY if continuous silence
    /// has exceeded `timeout_secs` after speech was already detected.
    pub fn update(&mut self, samples: &[f32], noise_gate: f32, timeout_secs: f32) -> bool {
        if samples.is_empty() {
            return false;
        }
        let buffer_rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();

        // 1. Smooth RMS energy
        self.smoothed_rms = self.smoothed_rms * 0.70 + buffer_rms * 0.30;

        // 2. Adapt noise floor (fast downward, slow upward drift for ambient floor)
        if buffer_rms < self.noise_floor {
            self.noise_floor = self.noise_floor * 0.90 + buffer_rms * 0.10;
        } else if buffer_rms < 0.005 {
            self.noise_floor = self.noise_floor * 0.998 + buffer_rms * 0.002;
        }
        self.noise_floor = self.noise_floor.clamp(0.0003, 0.004);

        // 3. Speech threshold: any speech energy above the noise floor and configured noise gate
        let gate = noise_gate.clamp(0.0005, 0.05);
        let voice_threshold = (self.noise_floor * 1.8).max(gate).max(0.0020);

        if self.smoothed_rms >= voice_threshold {
            if !self.speech_started {
                self.speech_start_time = Some(std::time::Instant::now());
            }
            self.speech_started = true;
            self.last_speech_time = Some(std::time::Instant::now());
            false
        } else if self.speech_started {
            if let Some(last_speech) = self.last_speech_time {
                if last_speech.elapsed().as_secs_f32() >= timeout_secs {
                    self.speech_started = false;
                    self.speech_start_time = None;
                    self.last_speech_time = None;
                    return true;
                }
            }
            false
        } else {
            false
        }
    }

    /// Checks if continuous silence duration has exceeded `threshold_secs` (e.g. 0.8s)
    /// to trigger a Rolling Commit segment finalization.
    #[allow(dead_code)]
    pub fn is_segment_silence(&self, threshold_secs: f32) -> bool {
        if self.speech_started {
            if let Some(last_speech) = self.last_speech_time {
                return last_speech.elapsed().as_secs_f32() >= threshold_secs;
            }
        }
        false
    }

    /// Checks if continuous speech without a pause has reached `max_duration_secs` (e.g. 12-15s)
    /// to trigger a Hard Cutoff chunk commit.
    #[allow(dead_code)]
    pub fn is_hard_cutoff(&self, max_duration_secs: f32) -> bool {
        if self.speech_started {
            if let Some(start_time) = self.speech_start_time {
                return start_time.elapsed().as_secs_f32() >= max_duration_secs;
            }
        }
        false
    }

    /// Resets speech detection timers after a segment has been committed.
    #[allow(dead_code)]
    pub fn reset_segment(&mut self) {
        self.speech_started = false;
        self.speech_start_time = None;
        self.last_speech_time = None;
    }
}

/// Finds the index of the local energy minimum in samples within a given time window.
/// Used by Hard Cutoff (12-15s) to cut chunks at natural inter-word pauses without clipping phonemes.
#[allow(dead_code)]
pub fn find_local_energy_minimum(
    samples: &[f32],
    sample_rate: u32,
    window_start_sec: f32,
    window_end_sec: f32,
) -> usize {
    let start_idx = ((sample_rate as f32 * window_start_sec) as usize).min(samples.len());
    let end_idx = ((sample_rate as f32 * window_end_sec) as usize).min(samples.len());
    if start_idx >= end_idx {
        return end_idx;
    }

    let frame_size = (sample_rate as usize * 30 / 1000).max(1); // 30ms frame (480 samples @ 16k)
    let search_slice = &samples[start_idx..end_idx];

    let mut min_rms = f32::MAX;
    let mut min_pos = start_idx;

    for (chunk_idx, chunk) in search_slice.chunks(frame_size).enumerate() {
        if chunk.is_empty() {
            continue;
        }
        let rms = (chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32).sqrt();
        if rms < min_rms {
            min_rms = rms;
            min_pos = start_idx + chunk_idx * frame_size;
        }
    }

    min_pos
}

/// Concatenates committed text and tail with normalized spacing.
/// Prevents duplicate spaces or awkward punctuation spacing.
pub fn safe_space_concatenate(committed: &str, tail: &str) -> String {
    let c_trimmed = committed.trim();
    let t_trimmed = tail.trim();

    if c_trimmed.is_empty() {
        return t_trimmed.to_string();
    }
    if t_trimmed.is_empty() {
        return c_trimmed.to_string();
    }

    let first_char = t_trimmed.chars().next().unwrap_or(' ');
    if matches!(
        first_char,
        '.' | ',' | '!' | '?' | ':' | ';' | '…' | '—' | '–'
    ) {
        format!("{}{}", c_trimmed, t_trimmed)
    } else {
        format!("{} {}", c_trimmed, t_trimmed)
    }
}

/// Normalizes a word token for deduplication comparison:
/// Converts to lowercase and removes non-alphanumeric leading/trailing characters.
fn normalize_word_for_match(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

/// Extracts the last `n` words from text to construct context prompts for Whisper.
pub fn get_last_n_words(text: &str, n: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return String::new();
    }
    let take_count = n.min(words.len());
    words[words.len() - take_count..].join(" ")
}

/// Performs Suffix-Prefix Match deduplication on chunk boundaries.
///
/// Due to acoustic overlap (300-400 ms) and language model priming, Whisper often
/// re-emits the last 1-2 words of the previous chunk in the tail.
/// This function:
/// 1. Checks if the first 2 words of `tail` match the last 2 words of `committed`.
/// 2. If not, checks if the first 1 word of `tail` matches the last 1 word of `committed`.
/// 3. Drops the duplicate words from `tail` before returning the concatenated result
///    with normalized spacing.
pub fn deduplicate_chunk_boundary(committed: &str, tail: &str) -> String {
    let c_trimmed = committed.trim();
    let t_trimmed = tail.trim();

    if c_trimmed.is_empty() {
        return t_trimmed.to_string();
    }
    if t_trimmed.is_empty() {
        return c_trimmed.to_string();
    }

    let c_words: Vec<&str> = c_trimmed.split_whitespace().collect();
    let t_words: Vec<&str> = t_trimmed.split_whitespace().collect();

    if c_words.is_empty() || t_words.is_empty() {
        return safe_space_concatenate(c_trimmed, t_trimmed);
    }

    let c_norms: Vec<String> = c_words
        .iter()
        .map(|w| normalize_word_for_match(w))
        .collect();
    let t_norms: Vec<String> = t_words
        .iter()
        .map(|w| normalize_word_for_match(w))
        .collect();

    // Check 2-word suffix-prefix match
    let combined = if c_norms.len() >= 2 && t_norms.len() >= 2 {
        let c_len = c_norms.len();
        if !c_norms[c_len - 2].is_empty()
            && !c_norms[c_len - 1].is_empty()
            && c_norms[c_len - 2] == t_norms[0]
            && c_norms[c_len - 1] == t_norms[1]
        {
            let remaining_tail = t_words[2..].join(" ");
            safe_space_concatenate(c_trimmed, &remaining_tail)
        } else {
            // Check 1-word suffix-prefix match
            let c_last = &c_norms[c_norms.len() - 1];
            let t_first = &t_norms[0];
            if !c_last.is_empty() && c_last == t_first {
                let remaining_tail = t_words[1..].join(" ");
                safe_space_concatenate(c_trimmed, &remaining_tail)
            } else {
                safe_space_concatenate(c_trimmed, t_trimmed)
            }
        }
    } else {
        // Check 1-word suffix-prefix match
        let c_last = &c_norms[c_norms.len() - 1];
        let t_first = &t_norms[0];
        if !c_last.is_empty() && c_last == t_first {
            let remaining_tail = t_words[1..].join(" ");
            safe_space_concatenate(c_trimmed, &remaining_tail)
        } else {
            safe_space_concatenate(c_trimmed, t_trimmed)
        }
    };

    clean_repetitive_phrases(&combined)
}

/// Drops trailing words that mark an utterance cut mid-phrase. A streamed
/// preview freezes at the moment of stop, which regularly lands on a function
/// word («…и», «…в», «…ну»); the user never finished that word, so it must not
/// appear in the final text. Also drops a dangling hyphen from a cut stutter.
pub fn trim_incomplete_tail(text: &str) -> String {
    const TAIL_FILLERS: [&str; 27] = [
        "и", "в", "во", "с", "со", "к", "ко", "по", "на", "за", "из", "от", "до", "у", "о", "об",
        "не", "ну", "а", "но", "что", "как", "это", "э", "the", "a", "an",
    ];
    let mut trimmed = text.trim_end();
    // A hesitation or a cut stutter leaves «э…», «ф-», «э» at the very end.
    loop {
        let stripped = trimmed
            .trim_end_matches(['…'])
            .trim_end()
            .trim_end_matches(['-', '–', '—'])
            .trim_end();
        if stripped.len() == trimmed.len() {
            break;
        }
        trimmed = stripped;
    }
    if trimmed.is_empty() {
        return String::new();
    }
    let mut words: Vec<&str> = trimmed.split_whitespace().collect();
    while let Some(last) = words.last() {
        let bare = last
            .trim_end_matches(['.', ',', '!', '?', ':', ';', '…'])
            .to_lowercase();
        if TAIL_FILLERS.contains(&bare.as_str()) {
            words.pop();
        } else {
            break;
        }
    }
    if words.is_empty() {
        return String::new();
    }
    words.join(" ")
}

pub fn strip_filler_phrases(text: &str) -> String {
    use regex::Regex;
    use std::sync::OnceLock;

    static PREAMBLE_RES: OnceLock<Vec<Regex>> = OnceLock::new();

    let fillers = [
        "Вот исправленный текст:",
        "Вот ваш исправленный текст:",
        "Here's the cleaned text:",
        "Here you go:",
        "Вот результат:",
        "Результат:",
        "Исправленный текст:",
        "Отредактированный текст:",
    ];
    let mut cleaned = text.to_string();
    for filler in fillers {
        if cleaned.trim().starts_with(filler) {
            cleaned = cleaned.trim().trim_start_matches(filler).trim().to_string();
        }
    }

    let preamble_patterns = [
        r"^Here is the formatted text:\s*",
        r"^Here's the formatted text:\s*",
        r"^Here is the cleaned text:\s*",
        r"^Here's the cleaned text:\s*",
        r"^Как просили,? вот (?:отформатированный|исправленный) текст:\s*",
    ];
    let res = PREAMBLE_RES.get_or_init(|| {
        preamble_patterns
            .iter()
            .filter_map(|p| Regex::new(&format!(r"(?i){}", p)).ok())
            .collect()
    });
    for re in res {
        cleaned = re.replace(&cleaned, "").to_string();
    }

    // If text is only punctuation/symbols or empty, return empty
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let has_alphanumeric = trimmed.chars().any(|c| c.is_alphanumeric());
    if !has_alphanumeric {
        return String::new();
    }

    cleaned
}

// ── Recording skip reasons ─────────────────────────────────────────────────

/// Why a recording was rejected before transcription, so the user can be told
/// instead of silently getting an empty result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingSkipReason {
    NoSamples,
    TooShort,
    TooQuiet,
}

impl RecordingSkipReason {
    pub fn as_str(&self) -> &'static str {
        match self {
            RecordingSkipReason::NoSamples => "no_samples",
            RecordingSkipReason::TooShort => "too_short",
            RecordingSkipReason::TooQuiet => "too_quiet",
        }
    }
}

/// Human-readable message for a skip reason, localized to the app language.
pub fn skip_reason_message(reason: RecordingSkipReason, app_lang: &str) -> String {
    match reason {
        RecordingSkipReason::NoSamples => {
            if app_lang == "ru" {
                "Микрофон не захватил звук. Проверьте микрофон.".to_string()
            } else {
                "The microphone didn't capture any sound. Check your microphone.".to_string()
            }
        }
        RecordingSkipReason::TooShort => {
            if app_lang == "ru" {
                "Запись слишком короткая. Говорите дольше.".to_string()
            } else {
                "The recording is too short. Speak a bit longer.".to_string()
            }
        }
        RecordingSkipReason::TooQuiet => {
            if app_lang == "ru" {
                "Запись слишком тихая. Говорите громче.".to_string()
            } else {
                "The recording is too quiet. Speak up.".to_string()
            }
        }
    }
}

/// Logs a skip reason and emits a 'recording-error' event with a human-readable
/// message, so the user sees why the recording produced no transcript.
pub fn emit_skip_reason<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    reason: RecordingSkipReason,
    app_lang: &str,
) {
    use tauri::Emitter;
    let msg = skip_reason_message(reason, app_lang);
    log::debug!("Recording skipped: {} ({})", reason.as_str(), msg);
    let _ = app.emit("recording-error", &msg);
}

/// Current UI language ("ru" or "en") from app state, defaulting to "ru".
pub fn app_language<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> String {
    use tauri::Manager;
    app.state::<crate::state::AppLanguage>()
        .0
        .lock()
        .map(|l| l.clone())
        .unwrap_or_else(|_| "ru".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── trim_incomplete_tail ────────────────────────────────────────────────

    #[test]
    fn tail_filler_words_are_trimmed() {
        assert_eq!(trim_incomplete_tail("Мы обсудим проект и"), "Мы обсудим проект");
        assert_eq!(trim_incomplete_tail("Он работает в"), "Он работает");
        assert_eq!(trim_incomplete_tail("Началось с"), "Началось");
    }

    #[test]
    fn trailing_hyphen_from_stutter_is_trimmed() {
        assert_eq!(trim_incomplete_tail("Переходим к ф-"), "Переходим к ф");
        assert_eq!(trim_incomplete_tail("Разработчик, э…"), "Разработчик,");
    }

    #[test]
    fn complete_sentence_is_kept() {
        assert_eq!(
            trim_incomplete_tail("Это финальная версия отчёта."),
            "Это финальная версия отчёта."
        );
    }

    #[test]
    fn meaningful_last_word_is_never_dropped() {
        assert_eq!(
            trim_incomplete_tail("Положи книгу на стол"),
            "Положи книгу на стол"
        );
    }

    #[test]
    fn chained_filler_tail_is_fully_trimmed() {
        assert_eq!(trim_incomplete_tail("И вот ну"), "И вот".trim_end());
    }

    #[test]
    fn empty_and_single_filler_inputs() {
        assert_eq!(trim_incomplete_tail(""), "");
        assert_eq!(trim_incomplete_tail("и"), "");
        assert_eq!(trim_incomplete_tail("---"), "");
    }

    // ── StreamingResampler ───────────────────────────────────────────────────

    #[test]
    fn streaming_resampler_matches_single_pass() {
        // 48 kHz sine, split into arbitrary 80 ms deltas.
        let rate = 48_000;
        let input: Vec<f32> = (0..rate * 2)
            .map(|i| (i as f32 * 0.05).sin() * 0.5)
            .collect();
        let single_pass = resample_to_16k(&input, rate, 16_000);

        let mut stream = StreamingResampler::new(rate, 16_000);
        let mut streamed: Vec<f32> = Vec::new();
        for delta in input.chunks((rate / 12) as usize) {
            streamed.extend_from_slice(&stream.process(delta));
        }
        assert_eq!(streamed.len(), single_pass.len());
        let max_diff = streamed
            .iter()
            .zip(single_pass.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_diff < 1.0 / 32768.0,
            "streamed resample diverged from single pass: {max_diff}"
        );
    }

    #[test]
    fn streaming_resampler_same_rate_passthrough() {
        let mut stream = StreamingResampler::new(16_000, 16_000);
        assert_eq!(stream.process(&[0.1, 0.2, 0.3]), vec![0.1, 0.2, 0.3]);
    }

    #[test]
    fn streaming_resampler_empty_delta_keeps_phase() {
        let mut stream = StreamingResampler::new(48_000, 16_000);
        let out = stream.process(&[0.0; 480]);
        assert!(!out.is_empty());
        let out_empty = stream.process(&[]);
        assert!(out_empty.is_empty());
        let out_next = stream.process(&[0.5; 480]);
        assert!(!out_next.is_empty());
    }

    // ── resample_to_16k ──────────────────────────────────────────────────────

    #[test]
    fn resample_same_rate_returns_copy() {
        let input = vec![1.0, 2.0, 3.0, 4.0];
        let output = resample_to_16k(&input, 16000, 16000);
        assert_eq!(input, output);
    }

    #[test]
    fn resample_empty_input() {
        let output = resample_to_16k(&[], 44100, 16000);
        assert!(output.is_empty());
    }

    #[test]
    fn resample_44100_to_16000_shortens() {
        let input = vec![0.0; 44100]; // 1 second at 44.1kHz
        let output = resample_to_16k(&input, 44100, 16000);
        assert_eq!(output.len(), 16000);
    }

    #[test]
    fn resample_preserves_silence() {
        let input = vec![0.0; 48000];
        let output = resample_to_16k(&input, 48000, 16000);
        assert!(output.iter().all(|&s| s == 0.0));
    }

    /// BE-11: `from_rate == 0` used to divide by zero, saturate `out_len` to
    /// `usize::MAX` and panic in `Vec::with_capacity`.
    #[test]
    fn resample_zero_from_rate_returns_empty_instead_of_panicking() {
        let input = vec![0.5; 4096];
        let output = resample_to_16k(&input, 0, 16000);
        assert!(output.is_empty());
    }

    #[test]
    fn resample_zero_to_rate_returns_empty() {
        let input = vec![0.5; 4096];
        let output = resample_to_16k(&input, 44100, 0);
        assert!(output.is_empty());
    }

    /// Same-rate shortcut used to run before the zero-rate guard; keep it a copy,
    /// and never let it through with a zero rate.
    #[test]
    fn resample_zero_rates_are_both_rejected() {
        assert!(resample_to_16k(&[1.0, 2.0], 0, 0).is_empty());
    }

    // ── copy_audio_delta (BE-1) ─────────────────────────────────────────────

    #[test]
    fn audio_delta_first_call_returns_everything() {
        let buffer = vec![1.0, 2.0, 3.0];
        let mut copied = 0usize;
        assert_eq!(copy_audio_delta(&buffer, &mut copied), vec![1.0, 2.0, 3.0]);
        assert_eq!(copied, 3);
    }

    #[test]
    fn audio_delta_returns_only_appended_samples() {
        let mut buffer = vec![1.0, 2.0];
        let mut copied = 0usize;
        assert_eq!(copy_audio_delta(&buffer, &mut copied), vec![1.0, 2.0]);

        buffer.extend_from_slice(&[3.0, 4.0, 5.0]);
        assert_eq!(copy_audio_delta(&buffer, &mut copied), vec![3.0, 4.0, 5.0]);
        assert_eq!(copied, 5);
    }

    #[test]
    fn audio_delta_is_empty_when_nothing_appended() {
        let buffer = vec![1.0, 2.0];
        let mut copied = 0usize;
        copy_audio_delta(&buffer, &mut copied);
        assert!(copy_audio_delta(&buffer, &mut copied).is_empty());
    }

    /// A cleared buffer invalidates the cursor: the next tick must re-read from the
    /// start, not skip audio that arrived before the cursor caught up.
    #[test]
    fn audio_delta_rewinds_when_buffer_shrank() {
        let mut copied = 100usize;
        let buffer = vec![1.0, 2.0];
        assert_eq!(copy_audio_delta(&buffer, &mut copied), vec![1.0, 2.0]);
        assert_eq!(copied, 2);

        let refilled = vec![7.0, 8.0, 9.0];
        copied = 1000;
        assert_eq!(copy_audio_delta(&refilled, &mut copied), refilled);
        assert_eq!(copied, 3);
    }

    #[test]
    fn audio_delta_concatenates_back_to_full_buffer() {
        let mut buffer: Vec<f32> = Vec::new();
        let mut copied = 0usize;
        let mut whole: Vec<f32> = Vec::new();
        for tick in 0..10 {
            let chunk = vec![tick as f32; 48];
            buffer.extend_from_slice(&chunk);
            whole.extend_from_slice(&copy_audio_delta(&buffer, &mut copied));
        }
        assert_eq!(whole, buffer);
    }

    // ── truncate_utf8_at_word (BE-7) ────────────────────────────────────────

    #[test]
    fn truncate_shortens_at_word_boundary() {
        assert_eq!(
            truncate_utf8_at_word("one two three four", 12),
            "one two".to_string()
        );
    }

    /// The panic this replaces: a 2-byte Cyrillic character straddling the cut.
    #[test]
    fn truncate_never_splits_multibyte_characters() {
        let text = "абвгдеёжзийклмн";
        for limit in 0..=text.len() {
            let out = truncate_utf8_at_word(text, limit);
            assert!(
                text.starts_with(&out),
                "limit {} produced {:?} which is not a prefix",
                limit,
                out
            );
            assert!(out.len() <= limit, "limit {} exceeded", limit);
        }
    }

    #[test]
    fn truncate_handles_cut_inside_emoji_and_cyrillic() {
        // 4-byte emoji followed by Cyrillic: any 1..4 byte offset from the start
        // lands inside a character.
        let text = "😀 привет мир";
        for limit in 0..=text.len() {
            let out = truncate_utf8_at_word(text, limit);
            assert!(text.starts_with(&out));
            assert!(out.len() <= limit);
        }
    }

    #[test]
    fn truncate_without_space_returns_prefix() {
        // 4 bytes of 2-byte Cyrillic is two characters, not three.
        assert_eq!(truncate_utf8_at_word("абвгд", 4), "аб".to_string());
    }

    #[test]
    fn truncate_noop_when_within_limit() {
        assert_eq!(truncate_utf8_at_word("short", 100), "short".to_string());
    }

    // ── clean_repetitive_phrases ─────────────────────────────────────────────

    #[test]
    fn clean_removes_duplicate_words() {
        let result = clean_repetitive_phrases("hello hello world");
        assert_eq!(result, "hello world");
    }

    #[test]
    fn clean_preserves_unique_words() {
        let result = clean_repetitive_phrases("hello world");
        assert_eq!(result, "hello world");
    }

    #[test]
    fn clean_empty_input() {
        let result = clean_repetitive_phrases("");
        assert_eq!(result, "");
    }

    #[test]
    fn clean_removes_hallucination_patterns() {
        // [music] is matched by remove_hallucinations which uses word-boundary regex
        // Brackets are not word chars, so the pattern must be in the explicit list
        let result = clean_repetitive_phrases("DimaTorzok hello world");
        assert_eq!(result, "hello world");
    }

    #[test]
    fn clean_removes_subtitles_pattern() {
        let result = clean_repetitive_phrases("hello world subtitles by amara.org");
        assert_eq!(result, "hello world");
    }

    #[test]
    fn clean_removes_stutter_dashes() {
        // "э-э" is dropped, real words stay untouched
        let result = clean_repetitive_phrases("э-э форматируется текст");
        assert_eq!(result, "форматируется текст");
    }

    #[test]
    fn clean_removes_stutter_dashes_keeps_words() {
        let result = clean_repetitive_phrases("мне не нравится то, как э-э форматируется текст");
        assert_eq!(result, "мне не нравится то, как форматируется текст");
    }

    #[test]
    fn clean_removes_loose_filler_words() {
        let result = clean_repetitive_phrases("и э вот ээ этот мм текст");
        assert_eq!(result, "и вот этот текст");
    }

    #[test]
    fn clean_keeps_short_real_words() {
        // "и", "на", "у" (preposition), "а" (conjunction) are real words and must NEVER be deleted
        let result = clean_repetitive_phrases("проверку у Сбера и этот а тот");
        assert_eq!(result, "проверку у Сбера и этот а тот");
    }

    #[test]
    fn clean_collapses_multi_word_ngram_repetitions() {
        let input = "И, конечно, в принципе, в принципе, в принципе, в принципе, в принципе.";
        let result = clean_repetitive_phrases(input);
        assert_eq!(result, "И, конечно, в принципе.");
    }

    #[test]
    fn clean_collapses_three_word_ngram_loop() {
        let input = "как бы так, как бы так, как бы так";
        let result = clean_repetitive_phrases(input);
        assert_eq!(result, "как бы так");
    }

    #[test]
    fn clean_collapses_punctuation_varied_repetitions() {
        let input = "слово, слово! слово.";
        let result = clean_repetitive_phrases(input);
        assert_eq!(result, "слово.");
    }

    #[test]
    fn clean_collapses_exact_user_sixty_eight_repetitions() {
        let mut input = String::from("И, конечно, ");
        for i in 0..68 {
            if i == 67 {
                input.push_str("в принципе.");
            } else {
                input.push_str("в принципе, ");
            }
        }
        let result = clean_repetitive_phrases(&input);
        assert_eq!(result, "И, конечно, в принципе.");
    }

    #[test]
    fn clean_collapses_elongated_letters_and_stutters() {
        let input = "Так, изучиии-- смотри, ф-форматер и «в-в-в-вид», тооо разные слова «ввввв»";
        let result = clean_repetitive_phrases(input);
        assert_eq!(
            result,
            "Так, изучи смотри, форматер и «вид», то разные слова «в»"
        );
    }

    #[test]
    fn clean_collapses_user_dictation_sample() {
        let input = "Иии, возможнооо, у нас где-то сбился pipeline какой-то. как-- что -м, система, когда яяя микрофон";
        let result = clean_repetitive_phrases(input);
        assert_eq!(
            result,
            "И, возможно, у нас где-то сбился pipeline какой-то. как что система, когда я микрофон"
        );
    }

    #[test]
    fn clean_preserves_legitimate_hyphenated_words() {
        let input = "по-русски из-за что-то как-нибудь во-первых";
        let result = clean_repetitive_phrases(input);
        assert_eq!(result, "по-русски из-за что-то как-нибудь во-первых");
    }

    // ── strip_filler_phrases ─────────────────────────────────────────────────

    #[test]
    fn strip_removes_russian_preamble() {
        let result = strip_filler_phrases("Вот исправленный текст: привет мир");
        assert_eq!(result, "привет мир");
    }

    #[test]
    fn strip_removes_english_preamble() {
        let result = strip_filler_phrases("Here's the cleaned text: hello world");
        assert_eq!(result, "hello world");
    }

    #[test]
    fn strip_preserves_normal_text() {
        let result = strip_filler_phrases("привет мир");
        assert_eq!(result, "привет мир");
    }

    #[test]
    fn strip_preserves_single_character() {
        let result = strip_filler_phrases("5");
        assert_eq!(result, "5");
        let result_letter = strip_filler_phrases("A");
        assert_eq!(result_letter, "A");
    }

    #[test]
    fn strip_returns_empty_for_punctuation_only() {
        let result = strip_filler_phrases("...");
        assert_eq!(result, "");
    }

    // ── remove_hallucinations ────────────────────────────────────────────────

    #[test]
    fn hallucination_removes_dima_torzok() {
        let result = remove_hallucinations("hello DimaTorzok world");
        assert_eq!(result, "hello world");
    }

    #[test]
    fn hallucination_preserves_vocabulary_words() {
        // Words like "партнёр", "реклама", "перевод", "тишина", "короче" must NEVER be stripped!
        let result = remove_hallucinations("наш партнёр спонсор запустил рекламу и перевод");
        assert_eq!(result, "наш партнёр спонсор запустил рекламу и перевод");
    }

    #[test]
    fn hallucination_preserves_normal_text() {
        let result = remove_hallucinations("привет мир");
        assert_eq!(result, "привет мир");
    }

    // ── VadTracker ───────────────────────────────────────────────────────────

    #[test]
    fn vad_tracker_does_not_trigger_before_speech() {
        let mut vad = VadTracker::new();
        let silence = vec![0.0001; 1600]; // 100ms silence
                                          // Should return false when no speech has ever occurred
        assert!(!vad.update(&silence, 0.002, 0.5));
        assert!(!vad.speech_started);
    }

    #[test]
    fn vad_tracker_detects_speech_start() {
        let mut vad = VadTracker::new();
        let loud_speech = vec![0.05; 1600]; // 100ms loud speech
        assert!(!vad.update(&loud_speech, 0.002, 0.5));
        assert!(!vad.update(&loud_speech, 0.002, 0.5));
        assert!(vad.speech_started);
    }

    #[test]
    fn vad_tracker_triggers_after_silence_timeout() {
        let mut vad = VadTracker::new();
        let loud_speech = vec![0.05; 1600];
        assert!(!vad.update(&loud_speech, 0.002, 0.05));
        assert!(!vad.update(&loud_speech, 0.002, 0.05));
        assert!(vad.speech_started);

        let silence = vec![0.0001; 1600];
        for _ in 0..15 {
            let _ = vad.update(&silence, 0.002, 0.05);
        }
        std::thread::sleep(std::time::Duration::from_millis(70));
        assert!(vad.update(&silence, 0.002, 0.05));
    }

    #[test]
    fn samples_to_i16_pcm_converts_correctly() {
        let input = vec![0.0_f32, 1.0_f32, -1.0_f32];
        let pcm = samples_to_i16_pcm(&input);
        assert_eq!(pcm.len(), 6);
        let sample_0 = i16::from_le_bytes([pcm[0], pcm[1]]);
        let sample_1 = i16::from_le_bytes([pcm[2], pcm[3]]);
        let sample_2 = i16::from_le_bytes([pcm[4], pcm[5]]);
        assert_eq!(sample_0, 0);
        assert_eq!(sample_1, 32767);
        assert_eq!(sample_2, -32767);
    }

    // ── PreSpeechRingBuffer ──────────────────────────────────────────────────

    #[test]
    fn pre_speech_ring_buffer_handles_wraparound_and_order() {
        let mut ring = PreSpeechRingBuffer::new(10, 1000); // 10 samples capacity
        ring.push(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        let extracted_partial = ring.extract();
        assert_eq!(extracted_partial, vec![1.0, 2.0, 3.0, 4.0, 5.0]);

        // Push more samples to wrap around
        ring.push(&[6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0]);
        let extracted_wrapped = ring.extract();
        // Total capacity is 10, oldest (1.0, 2.0) dropped, retaining [3.0..12.0]
        assert_eq!(extracted_wrapped.len(), 10);
        assert_eq!(
            extracted_wrapped,
            vec![3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0]
        );
    }

    #[test]
    fn pre_speech_ring_buffer_clear() {
        let mut ring = PreSpeechRingBuffer::new(10, 1000);
        ring.push(&[1.0, 2.0, 3.0]);
        ring.clear();
        assert_eq!(ring.extract(), Vec::<f32>::new());
    }

    // ── Rolling Commit & Deduplication ───────────────────────────────────────

    #[test]
    fn safe_space_concatenate_normal_words() {
        assert_eq!(safe_space_concatenate("Привет", "мир"), "Привет мир");
        assert_eq!(
            safe_space_concatenate("  Привет  ", "  мир  "),
            "Привет мир"
        );
    }

    #[test]
    fn safe_space_concatenate_handles_empty() {
        assert_eq!(safe_space_concatenate("", "мир"), "мир");
        assert_eq!(safe_space_concatenate("Привет", ""), "Привет");
        assert_eq!(safe_space_concatenate("", ""), "");
    }

    #[test]
    fn safe_space_concatenate_punctuation_no_extra_space() {
        assert_eq!(
            safe_space_concatenate("Привет", ", как дела?"),
            "Привет, как дела?"
        );
        assert_eq!(
            safe_space_concatenate("Привет", ". Это круто."),
            "Привет. Это круто."
        );
        assert_eq!(safe_space_concatenate("Привет", "! Ура!"), "Привет! Ура!");
    }

    #[test]
    fn get_last_n_words_extracts_correct_count() {
        let text = "один два три четыре пять шесть семь восемь девять десять";
        assert_eq!(get_last_n_words(text, 3), "восемь девять десять");
        assert_eq!(get_last_n_words(text, 5), "шесть семь восемь девять десять");
        assert_eq!(get_last_n_words("один два", 5), "один два");
        assert_eq!(get_last_n_words("", 5), "");
    }

    #[test]
    fn deduplicate_chunk_boundary_two_words_match() {
        let committed = "мы настроили роутинг в Next.js";
        let tail = "в Next.js и задеплоили на Docker";
        let result = deduplicate_chunk_boundary(committed, tail);
        assert_eq!(
            result,
            "мы настроили роутинг в Next.js и задеплоили на Docker"
        );
    }

    #[test]
    fn deduplicate_chunk_boundary_one_word_match() {
        let committed = "мы пошли в кино";
        let tail = "кино было классным";
        let result = deduplicate_chunk_boundary(committed, tail);
        assert_eq!(result, "мы пошли в кино было классным");
    }

    #[test]
    fn deduplicate_chunk_boundary_no_overlap() {
        let committed = "первое предложение";
        let tail = "второе предложение";
        let result = deduplicate_chunk_boundary(committed, tail);
        assert_eq!(result, "первое предложение второе предложение");
    }

    #[test]
    fn deduplicate_chunk_boundary_with_punctuation() {
        let committed = "Привет, мир!";
        let tail = "мир! Как дела?";
        let result = deduplicate_chunk_boundary(committed, tail);
        assert_eq!(result, "Привет, мир! Как дела?");
    }

    #[test]
    fn find_local_energy_minimum_locates_dip() {
        let sample_rate = 1000;
        let mut samples = vec![0.5_f32; 15000]; // 15s of audio
                                                // Insert silence dip between 13.0s and 13.2s
        for s in &mut samples[13000..13200] {
            *s = 0.0001;
        }
        let min_idx = find_local_energy_minimum(&samples, sample_rate, 12.0, 15.0);
        assert!(min_idx >= 13000 && min_idx <= 13200);
    }

    #[test]
    fn vad_tracker_segment_silence_and_hard_cutoff() {
        let mut vad = VadTracker::new();
        assert!(!vad.is_segment_silence(0.8));
        assert!(!vad.is_hard_cutoff(12.0));

        let speech = vec![0.05_f32; 1600];
        vad.update(&speech, 0.002, 5.0);
        assert!(vad.speech_started);

        // Sleep to simulate silence pause
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(vad.is_segment_silence(0.04));

        vad.reset_segment();
        assert!(!vad.speech_started);
        assert!(!vad.is_segment_silence(0.01));
    }

    // ── Local Formatter & Parasite Cleaner ───────────────────────────────────

    #[test]
    fn collapse_elongated_chars_handles_repetitions_and_preserves_doubles() {
        assert_eq!(collapse_elongated_chars("тооо"), "то");
        assert_eq!(collapse_elongated_chars("Иии"), "И");
        assert_eq!(collapse_elongated_chars("«ввввв»"), "«в»");
        assert_eq!(collapse_elongated_chars("возможнооо"), "возможно");
        assert_eq!(collapse_elongated_chars("яяя"), "я");
        assert_eq!(collapse_elongated_chars("длинный"), "длинный");
        assert_eq!(collapse_elongated_chars("see"), "see");
        assert_eq!(collapse_elongated_chars("soooo"), "so");
    }

    #[test]
    fn collapse_hyphenated_stutters_removes_stutters_and_preserves_words() {
        assert_eq!(collapse_hyphenated_stutters("ф-форматер"), "форматер");
        assert_eq!(collapse_hyphenated_stutters("«в-в-в-вид»"), "«вид»");
        assert_eq!(collapse_hyphenated_stutters("w-w-what"), "what");
        assert_eq!(collapse_hyphenated_stutters("по-русски"), "по-русски");
        assert_eq!(collapse_hyphenated_stutters("из-за"), "из-за");
        assert_eq!(collapse_hyphenated_stutters("что-то"), "что-то");
    }

    #[test]
    fn clean_punctuation_artifacts_cleans_dashes_and_commas() {
        assert_eq!(clean_punctuation_artifacts("как-- что"), "как что");
        assert_eq!(
            clean_punctuation_artifacts("делал,, правку"),
            "делал, правку"
        );
        assert_eq!(clean_punctuation_artifacts("-м, привет"), "м, привет");
        assert_eq!(
            clean_punctuation_artifacts("тест, . дальше"),
            "тест. дальше"
        );
    }

    #[test]
    fn clean_repetitive_phrases_removes_fillers_and_stutters() {
        let input = "тооо разные слова типа «в-в-в-вид», ф-форматер иии возможнооо как-- что";
        let cleaned = clean_repetitive_phrases(input);
        assert!(!cleaned.contains("тооо"));
        assert!(!cleaned.contains("в-в-в-вид"));
        assert!(!cleaned.contains("ф-форматер"));
        assert!(!cleaned.contains("возможнооо"));
        assert!(!cleaned.contains("как-- что"));
        assert!(cleaned.contains("форматер"));
        assert!(cleaned.contains("«вид»"));
        assert!(cleaned.contains("как что"));

        // Prepositions should never be deleted
        let prep = "я пошел в магазин и купил хлеб";
        assert_eq!(
            clean_repetitive_phrases(prep),
            "я пошел в магазин и купил хлеб"
        );

        // Hesitations should be stripped
        let fillers = "э-э-э это эээ тест ммм";
        assert_eq!(clean_repetitive_phrases(fillers), "это тест");
    }
}
