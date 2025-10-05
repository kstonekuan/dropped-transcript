use anyhow::Result;
use std::sync::{Arc, Mutex};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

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

    pub fn transcribe(&self, pcm_f32: &[f32]) -> Result<Vec<String>> {
        let context = self
            .context
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to lock context: {e}"))?;

        let ctx = context
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Whisper context not initialized"))?;

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_n_threads(4);
        params.set_translate(false);
        params.set_single_segment(false);
        params.set_print_realtime(false);
        params.set_print_progress(false);

        let mut state = ctx.create_state()?;
        state.full(params, pcm_f32)?;

        let num_segments = state.full_n_segments();
        let mut segments = Vec::new();

        for i in 0..num_segments {
            let segment = state
                .get_segment(i)
                .ok_or_else(|| anyhow::anyhow!("Failed to get segment {i}"))?;
            let segment_text = segment.to_str()?;
            if !segment_text.trim().is_empty() {
                segments.push(segment_text.to_string());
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
