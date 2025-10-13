use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

/// A transcribed segment with text and timing information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentData {
    pub text: String,
    pub start_time_cs: i64, // start time in centiseconds (10ms units)
    pub end_time_cs: i64,   // end time in centiseconds
}

/// Check if audio chunk is silent/blank based on RMS energy
fn is_silent_audio(pcm_f32: &[f32], threshold: f32) -> bool {
    if pcm_f32.is_empty() {
        return true;
    }

    // Calculate RMS (Root Mean Square) energy
    let sum_squares: f32 = pcm_f32.iter().map(|&sample| sample * sample).sum();
    #[allow(clippy::cast_precision_loss)]
    let rms = (sum_squares / pcm_f32.len() as f32).sqrt();

    rms < threshold
}

/// Check if text contains only noise patterns (punctuation, ellipses, brackets, etc.)
fn is_noise_only(text: &str) -> bool {
    // Remove common noise patterns and check if anything meaningful remains
    let cleaned = text
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '.' | ',' | '!' | '?' | '-' | '_' | '[' | ']' | '(' | ')' | ' ' | '\n' | '\t'
            )
        })
        .collect::<String>();

    cleaned.is_empty()
}

pub struct WhisperTranscriber {
    context: Arc<Mutex<Option<WhisperContext>>>,
}

impl WhisperTranscriber {
    pub fn new() -> Self {
        Self {
            context: Arc::new(Mutex::new(None)),
        }
    }

    pub fn initialize(&self, model_path: &str) -> Result<()> {
        let params = WhisperContextParameters::default();
        let ctx = WhisperContext::new_with_params(model_path, params)?;

        let mut context = self
            .context
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to lock context: {e}"))?;
        *context = Some(ctx);

        Ok(())
    }

    pub fn transcribe(&self, pcm_f32: &[f32]) -> Result<Vec<SegmentData>> {
        // Early return if audio is silent (threshold: 0.01 for normalized audio)
        if is_silent_audio(pcm_f32, 0.01) {
            return Ok(Vec::new());
        }

        let context = self
            .context
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to lock context: {e}"))?;

        let ctx = context
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Whisper context not initialized"))?;

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });

        // Performance and threading (optimized for tiny model with 5-second chunks)
        // Tiny model is already very fast, using 2 threads is optimal for real-time
        params.set_n_threads(2);
        params.set_translate(false);

        // Real-time transcription optimizations
        params.set_single_segment(false); // Allow multiple segments per chunk
        params.set_no_context(false); // Maintain context across chunks for accuracy
        params.set_language(Some("en")); // English-only for better performance

        // Disable output during processing
        params.set_print_realtime(false);
        params.set_print_progress(false);
        params.set_print_special(false);
        params.set_print_timestamps(false);

        let mut state = ctx.create_state()?;
        state.full(params, pcm_f32)?;

        let num_segments = state.full_n_segments();
        let mut segments = Vec::new();

        for i in 0..num_segments {
            let segment = state
                .get_segment(i)
                .ok_or_else(|| anyhow::anyhow!("Failed to get segment {i}"))?;
            let segment_text = segment.to_str()?;
            let trimmed = segment_text.trim();

            // Filter out empty segments, noise, and Whisper's blank audio marker
            if !trimmed.is_empty()
                && trimmed.len() > 1
                && !is_noise_only(trimmed)
                && !trimmed.contains("[BLANK_AUDIO]")
            {
                segments.push(SegmentData {
                    text: segment_text.to_string(),
                    start_time_cs: segment.start_timestamp(),
                    end_time_cs: segment.end_timestamp(),
                });
            }
        }

        Ok(segments)
    }
}

impl Default for WhisperTranscriber {
    fn default() -> Self {
        Self::new()
    }
}
