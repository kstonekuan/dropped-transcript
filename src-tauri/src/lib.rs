#![allow(clippy::needless_pass_by_value, clippy::used_underscore_binding)] // Tauri macros

mod network;
mod webrtc_peer;
mod whisper;

use network::{NetworkMode, NetworkMonitor, NetworkStatus};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tauri::Manager;
use webrtc_peer::WebRTCPeer;
use whisper::WhisperTranscriber;

/// Default bundled Whisper model filename (tiny for real-time performance)
/// NOTE: This must match the model specified in tauri.conf.json resources
const DEFAULT_MODEL_FILENAME: &str = "ggml-tiny.en-q5_1.bin";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub text: String,
    pub timestamp: u64,
    pub was_delivered: bool,
    pub start_time_cs: i64, // segment start time in centiseconds (10ms units)
    pub end_time_cs: i64,   // segment end time in centiseconds
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptResult {
    pub segments: Vec<TranscriptSegment>,
    pub network_status: NetworkStatus,
}

struct AppState {
    transcriber: Arc<WhisperTranscriber>,
    network_monitor: Arc<NetworkMonitor>,
    webrtc_peer: Arc<Mutex<Option<WebRTCPeer>>>,
}

#[tauri::command]
fn get_bundled_model_path(app: tauri::AppHandle) -> Result<String, String> {
    let resource_path = app
        .path()
        .resource_dir()
        .map_err(|e| format!("Failed to get resource dir: {e}"))?;

    let model_path = resource_path.join("models").join(DEFAULT_MODEL_FILENAME);

    if model_path.exists() {
        model_path
            .to_str()
            .ok_or_else(|| "Invalid model path".to_string())
            .map(std::string::ToString::to_string)
    } else {
        Err("Bundled model not found".to_string())
    }
}

#[tauri::command]
fn initialize_whisper(
    model_path: String,
    state: tauri::State<Arc<Mutex<AppState>>>,
) -> Result<String, String> {
    let app_state = state
        .lock()
        .map_err(|e| format!("Failed to lock state: {e}"))?;

    app_state
        .transcriber
        .initialize(&model_path)
        .map_err(|e| format!("Failed to initialize Whisper: {e}"))?;

    Ok("Whisper model initialized successfully".to_string())
}

#[tauri::command]
fn transcribe_audio_chunk(
    pcm_f32: Vec<f32>,
    capture_timestamp_ms: u64,
    state: tauri::State<Arc<Mutex<AppState>>>,
) -> Result<TranscriptResult, String> {
    let app_state = state
        .lock()
        .map_err(|e| format!("Failed to lock state: {e}"))?;

    let segment_data = app_state
        .transcriber
        .transcribe(&pcm_f32)
        .map_err(|e| format!("Transcription failed: {e}"))?;

    let network_status = app_state.network_monitor.get_status();

    #[allow(clippy::cast_possible_truncation)]
    let segments = segment_data
        .into_iter()
        .map(|data| {
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis().min(u128::from(u64::MAX)) as u64)
                .unwrap_or(0);

            // Calculate absolute timestamps by adding capture time to relative segment times
            // Segment times are in centiseconds (10ms), convert to milliseconds for absolute time
            #[allow(
                clippy::cast_sign_loss,
                clippy::cast_possible_truncation,
                clippy::cast_possible_wrap
            )]
            let start_time_absolute_cs = (capture_timestamp_ms / 10) as i64 + data.start_time_cs;
            #[allow(
                clippy::cast_sign_loss,
                clippy::cast_possible_truncation,
                clippy::cast_possible_wrap
            )]
            let end_time_absolute_cs = (capture_timestamp_ms / 10) as i64 + data.end_time_cs;

            TranscriptSegment {
                text: data.text,
                timestamp,
                was_delivered: network_status.connection_ok,
                start_time_cs: start_time_absolute_cs,
                end_time_cs: end_time_absolute_cs,
            }
        })
        .collect();

    Ok(TranscriptResult {
        segments,
        network_status,
    })
}

#[tauri::command]
fn get_network_status(state: tauri::State<Arc<Mutex<AppState>>>) -> NetworkStatus {
    state.lock().map_or_else(
        |_| NetworkStatus {
            connection_ok: false,
            rtt: None,
            timestamp: 0,
            mode: NetworkMode::Simulated,
        },
        |app_state| app_state.network_monitor.get_status(),
    )
}

#[tauri::command]
fn set_network_mode(
    mode: String,
    state: tauri::State<Arc<Mutex<AppState>>>,
) -> Result<String, String> {
    let network_mode =
        NetworkMode::from_str(&mode).ok_or_else(|| format!("Invalid network mode: {mode}"))?;

    if let Ok(app_state) = state.lock() {
        app_state.network_monitor.set_mode(network_mode);
        Ok(format!("Network mode set to: {mode}"))
    } else {
        Err("Failed to lock app state".to_string())
    }
}

#[tauri::command]
async fn create_webrtc_offer(
    state: tauri::State<'_, Arc<Mutex<AppState>>>,
) -> Result<String, String> {
    let (network_monitor, webrtc_peer_mutex) = {
        let app_state = state
            .lock()
            .map_err(|e| format!("Failed to lock state: {e}"))?;
        (
            Arc::clone(&app_state.network_monitor),
            Arc::clone(&app_state.webrtc_peer),
        )
    };

    let peer = WebRTCPeer::new(network_monitor);
    let offer = peer
        .create_offer()
        .await
        .map_err(|e| format!("Failed to create offer: {e}"))?;

    *webrtc_peer_mutex
        .lock()
        .map_err(|e| format!("Failed to lock webrtc_peer: {e}"))? = Some(peer);

    Ok(offer)
}

#[tauri::command]
async fn create_webrtc_answer(
    offer: String,
    state: tauri::State<'_, Arc<Mutex<AppState>>>,
) -> Result<String, String> {
    let (network_monitor, webrtc_peer_mutex) = {
        let app_state = state
            .lock()
            .map_err(|e| format!("Failed to lock state: {e}"))?;
        (
            Arc::clone(&app_state.network_monitor),
            Arc::clone(&app_state.webrtc_peer),
        )
    };

    let peer = WebRTCPeer::new(network_monitor);
    let answer = peer
        .create_answer(&offer)
        .await
        .map_err(|e| format!("Failed to create answer: {e}"))?;

    *webrtc_peer_mutex
        .lock()
        .map_err(|e| format!("Failed to lock webrtc_peer: {e}"))? = Some(peer);

    Ok(answer)
}

#[tauri::command]
async fn set_webrtc_answer(
    answer: String,
    state: tauri::State<'_, Arc<Mutex<AppState>>>,
) -> Result<String, String> {
    let webrtc_peer_mutex = {
        let app_state = state
            .lock()
            .map_err(|e| format!("Failed to lock state: {e}"))?;
        Arc::clone(&app_state.webrtc_peer)
    };

    let peer = {
        let peer_guard = webrtc_peer_mutex
            .lock()
            .map_err(|e| format!("Failed to lock webrtc_peer: {e}"))?;
        peer_guard
            .as_ref()
            .ok_or_else(|| "No WebRTC peer connection".to_string())?
            .clone()
    };

    peer.set_answer(&answer)
        .await
        .map_err(|e| format!("Failed to set answer: {e}"))?;

    Ok("Answer set successfully".to_string())
}

#[tauri::command]
async fn close_webrtc_connection(
    state: tauri::State<'_, Arc<Mutex<AppState>>>,
) -> Result<String, String> {
    let webrtc_peer_mutex = {
        let app_state = state
            .lock()
            .map_err(|e| format!("Failed to lock state: {e}"))?;
        Arc::clone(&app_state.webrtc_peer)
    };

    let peer = {
        let mut peer_guard = webrtc_peer_mutex
            .lock()
            .map_err(|e| format!("Failed to lock webrtc_peer: {e}"))?;
        peer_guard.take()
    };

    if let Some(peer) = peer {
        peer.close()
            .await
            .map_err(|e| format!("Failed to close connection: {e}"))?;
    }

    Ok("Connection closed".to_string())
}

#[tauri::command]
fn simulate_network_heartbeat(rtt: u64, state: tauri::State<Arc<Mutex<AppState>>>) {
    if let Ok(app_state) = state.lock() {
        app_state.network_monitor.simulate_heartbeat(rtt);
    }
}

#[tauri::command]
fn mark_network_connected(rtt: u64, state: tauri::State<Arc<Mutex<AppState>>>) {
    if let Ok(app_state) = state.lock() {
        app_state.network_monitor.mark_connected(rtt);
    }
}

#[tauri::command]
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
        webrtc_peer: Arc::new(Mutex::new(None)),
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
            set_network_mode,
            create_webrtc_offer,
            create_webrtc_answer,
            set_webrtc_answer,
            close_webrtc_connection,
            simulate_network_heartbeat,
            mark_network_connected,
            mark_network_disconnected
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
