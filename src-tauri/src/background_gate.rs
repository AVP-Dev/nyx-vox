use tauri::{AppHandle, Manager, Runtime};

pub(crate) struct BackgroundGate {
    threshold: f32,
    frame_samples: usize,
    tail_samples: usize,
    remaining: usize,
}

impl BackgroundGate {
    pub(crate) fn for_capture<R: Runtime>(app: &AppHandle<R>, sample_rate: u32) -> Self {
        let threshold = app
            .try_state::<crate::state::NoiseGateThreshold>()
            .and_then(|state| state.0.lock().ok().map(|value| *value))
            .unwrap_or(crate::state::DEFAULT_NOISE_GATE);
        Self::new(threshold, sample_rate)
    }

    fn new(threshold: f32, sample_rate: u32) -> Self {
        Self {
            threshold,
            frame_samples: ((sample_rate / 50) as usize).max(1),
            tail_samples: (sample_rate as usize * 320) / 1000,
            remaining: 0,
        }
    }

    pub(crate) fn filter(&mut self, audio: &mut [f32]) {
        if self.threshold <= 0.0005 {
            return;
        }

        for frame in audio.chunks_mut(self.frame_samples) {
            let rms = (frame.iter().map(|sample| sample * sample).sum::<f32>()
                / frame.len() as f32)
                .sqrt();
            if rms >= self.threshold {
                self.remaining = self.tail_samples;
            } else {
                let keep = self.remaining.min(frame.len());
                frame[keep..].fill(0.0);
                self.remaining -= keep;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: u32 = 48_000;

    #[test]
    fn default_gate_mutes_a_level_between_the_old_and_new_defaults() {
        let threshold = crate::state::NoiseGateThreshold::default()
            .0
            .into_inner()
            .unwrap();
        assert_eq!(threshold, 0.008);
        let mut gate = BackgroundGate::new(threshold, RATE);
        let mut samples = [0.006; 960];
        gate.filter(&mut samples);
        assert_eq!(samples, [0.0; 960]);
    }

    #[test]
    fn mutes_background_before_speech_without_changing_duration() {
        let mut gate = BackgroundGate::new(0.006, RATE);
        let mut background = vec![0.004; 1920];
        gate.filter(&mut background);
        assert_eq!(background, vec![0.0; 1920]);
    }

    #[test]
    fn preserves_voice_and_keeps_quiet_endings_for_320_ms_across_callbacks() {
        let mut gate = BackgroundGate::new(0.006, RATE);
        let mut voice = vec![0.018; 960];
        gate.filter(&mut voice);
        assert_eq!(voice, vec![0.018; 960]);

        for count in [137, 4800, 10_423] {
            let mut quiet_ending = vec![0.004; count];
            gate.filter(&mut quiet_ending);
            assert_eq!(quiet_ending, vec![0.004; count]);
        }

        let mut background = vec![0.004; 960];
        gate.filter(&mut background);
        assert_eq!(background, vec![0.0; 960]);
    }

    #[test]
    fn disabled_gate_preserves_quiet_input() {
        let mut gate = BackgroundGate::new(0.0005, RATE);
        let mut samples = [0.0001; 16];
        gate.filter(&mut samples);
        assert_eq!(samples, [0.0001; 16]);
    }
}
