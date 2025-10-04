mod network;
mod whisper;

use network::{NetworkMonitor, NetworkStatus};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tauri::Manager;
use whisper::WhisperTranscriber;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub text: String,
    pub timestamp: u64,
    pub was_delivered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptResult {
    pub segments: Vec<TranscriptSegment>,
    pub network_status: NetworkStatus,
}

struct AppState {
    transcriber: Arc<WhisperTranscriber>,
    network_monitor: Arc<NetworkMonitor>,
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri requires owned AppHandle
fn get_bundled_model_path(app: tauri::AppHandle) -> Result<String, String> {
    let resource_path = app
        .path()
        .resource_dir()
        .map_err(|e| format!("Failed to get resource dir: {e}"))?;

    let model_path = resource_path.join("models").join("ggml-tiny-q5_1.bin");

    if model_path.exists() {
        model_path.to_str()
            .ok_or_else(|| "Invalid model path".to_string())
            .map(std::string::ToString::to_string)
    } else {
        Err("Bundled model not found".to_string())
    }
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri requires owned values for deserialization
fn initialize_whisper(
    model_path: String,
    state: tauri::State<Arc<Mutex<AppState>>>,
) -> Result<String, String> {
    let app_state = state.lock()
        .map_err(|e| format!("Failed to lock state: {e}"))?;

    app_state
        .transcriber
        .initialize(&model_path)
        .map_err(|e| format!("Failed to initialize Whisper: {e}"))?;

    Ok("Whisper model initialized successfully".to_string())
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri requires owned values for deserialization
fn transcribe_audio_chunk(
    pcm_f32: Vec<f32>,
    state: tauri::State<Arc<Mutex<AppState>>>,
) -> Result<TranscriptResult, String> {
    let app_state = state.lock()
        .map_err(|e| format!("Failed to lock state: {e}"))?;

    let segment_texts = app_state
        .transcriber
        .transcribe(&pcm_f32)
        .map_err(|e| format!("Transcription failed: {e}"))?;

    let network_status = app_state.network_monitor.get_status();

    #[allow(clippy::cast_possible_truncation)]
    let segments = segment_texts.into_iter().map(|text| {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis().min(u128::from(u64::MAX)) as u64)
            .unwrap_or(0);

        TranscriptSegment {
            text,
            timestamp,
            was_delivered: network_status.connection_ok,
        }
    }).collect();

    Ok(TranscriptResult {
        segments,
        network_status,
    })
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri requires owned State
fn get_network_status(state: tauri::State<Arc<Mutex<AppState>>>) -> NetworkStatus {
    state.lock()
        .map_or_else(|_| NetworkStatus {
            connection_ok: false,
            rtt: None,
            timestamp: 0,
        }, |app_state| app_state.network_monitor.get_status())
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri requires owned State
fn simulate_network_heartbeat(
    rtt: u64,
    state: tauri::State<Arc<Mutex<AppState>>>,
) {
    if let Ok(app_state) = state.lock() {
        app_state.network_monitor.simulate_heartbeat(rtt);
    }
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri requires owned State
fn mark_network_connected(
    rtt: u64,
    state: tauri::State<Arc<Mutex<AppState>>>,
) {
    if let Ok(app_state) = state.lock() {
        app_state.network_monitor.mark_connected(rtt);
    }
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri requires owned State
fn mark_network_disconnected(state: tauri::State<Arc<Mutex<AppState>>>) {
    if let Ok(app_state) = state.lock() {
        app_state.network_monitor.mark_disconnected();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = Arc::new(Mutex::new(AppState {
        transcriber: Arc::new(WhisperTranscriber::new()),
        network_monitor: Arc::new(NetworkMonitor::new(500)),
    }));

    #[allow(clippy::expect_used)] // Application must exit if Tauri fails to start
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            get_bundled_model_path,
            initialize_whisper,
            transcribe_audio_chunk,
            get_network_status,
            simulate_network_heartbeat,
            mark_network_connected,
            mark_network_disconnected
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
