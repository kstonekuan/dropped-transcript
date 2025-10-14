use anyhow::Result;
use axum::{
    extract::{
        ws::{Message, WebSocket},
        State, WebSocketUpgrade,
    },
    http::{HeaderValue, Method},
    response::IntoResponse,
    routing::get,
    Router,
};
use clap::Parser;
use dropped_transcript_lib::{network::NetworkMonitor, webrtc_peer::WebRTCPeer};
use futures::{sink::SinkExt, stream::StreamExt};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::{broadcast, Mutex};
use tower_http::cors::{Any, CorsLayer};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SdpMessage {
    sdp: String,
    offer_id: String,
}

struct AppState {
    peer: Arc<Mutex<Option<WebRTCPeer>>>,
    network_monitor: Arc<Mutex<Arc<NetworkMonitor>>>,
    // Broadcast channel for signaling offers to WebSocket clients
    offer_tx: broadcast::Sender<SdpMessage>,
    // Broadcast channel for WebSocket connection events
    ws_connect_tx: broadcast::Sender<()>,
    // Current WebRTC connection state
    current_state: Arc<Mutex<dropped_transcript_lib::webrtc_peer::RTCPeerConnectionState>>,
}

#[derive(Parser, Debug)]
#[command(author, version, about = "Dropped Transcript - WebRTC Peer Server")]
struct CliArguments {
    /// Port to listen on
    #[arg(short, long, default_value = "8080")]
    port: u16,

    /// Host to bind to
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
}

async fn websocket_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(|socket| handle_websocket(socket, state))
}

async fn handle_websocket(socket: WebSocket, state: Arc<AppState>) {
    let (mut sender, mut receiver) = socket.split();

    // Subscribe to offer broadcasts
    let mut offer_rx = state.offer_tx.subscribe();

    println!("🔌 WebSocket client connected");

    // Signal that WebSocket client has connected (network is healthy)
    let _ = state.ws_connect_tx.send(());

    // Send offer if WebRTC is New (initial connection) or Connected
    // If Disconnected/Failed, let ICE restart send fresh offer with new candidates
    let current_state = *state.current_state.lock().await;
    if current_state == dropped_transcript_lib::webrtc_peer::RTCPeerConnectionState::New
        || current_state == dropped_transcript_lib::webrtc_peer::RTCPeerConnectionState::Connected
    {
        if let Some(peer) = state.peer.lock().await.as_ref() {
            if let (Some(sdp), Some(offer_id)) = (
                peer.get_local_description().await,
                peer.get_offer_id().await,
            ) {
                let msg = SdpMessage { sdp, offer_id };
                if let Ok(json) = serde_json::to_string(&serde_json::json!({
                    "type": "offer",
                    "data": msg
                })) {
                    if sender.send(Message::Text(json.into())).await.is_err() {
                        println!("❌ Failed to send initial offer to WebSocket client");
                        return;
                    }
                    println!("✅ Offer sent to WebSocket client");
                }
            }
        }
    } else {
        println!("📝 WebRTC not connected (state: {current_state:?}), waiting for ICE restart to send fresh offer");
    }

    // Spawn task to forward offer broadcasts to this client
    let state_clone = Arc::clone(&state);
    let sender_task = tokio::spawn(async move {
        while let Ok(offer_msg) = offer_rx.recv().await {
            if let Ok(json) = serde_json::to_string(&serde_json::json!({
                "type": "offer",
                "data": offer_msg
            })) {
                if sender.send(Message::Text(json.into())).await.is_err() {
                    break;
                }
            }
        }
    });

    // Handle incoming messages (answers from client)
    while let Some(msg) = receiver.next().await {
        match msg {
            Ok(Message::Text(text)) => {
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text) {
                    if parsed["type"] == "answer" {
                        if let Ok(answer_msg) =
                            serde_json::from_value::<SdpMessage>(parsed["data"].clone())
                        {
                            // Handle answer
                            if let Some(peer) = state_clone.peer.lock().await.as_ref() {
                                match peer.set_answer(&answer_msg.sdp, &answer_msg.offer_id).await {
                                    Ok(()) => {
                                        println!("✅ Answer received via WebSocket (waiting for connection...)");
                                    }
                                    Err(e) => {
                                        eprintln!("❌ Failed to set answer: {e}");
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Ok(Message::Close(_)) => break,
            Err(e) => {
                eprintln!("WebSocket error: {e}");
                break;
            }
            _ => {}
        }
    }

    sender_task.abort();
    println!("🔌 WebSocket client disconnected");
}

/// Setup a new peer connection with monitoring
/// Returns the peer, network monitor, and state change receiver
async fn setup_peer_connection() -> Result<(
    WebRTCPeer,
    Arc<NetworkMonitor>,
    broadcast::Receiver<dropped_transcript_lib::webrtc_peer::RTCPeerConnectionState>,
)> {
    // Create fresh NetworkMonitor for this connection
    let new_monitor = Arc::new(NetworkMonitor::new(500));
    let peer = WebRTCPeer::new(Arc::clone(&new_monitor));
    peer.create_offer().await?;

    // Subscribe to connection state changes before storing the peer
    let state_rx = peer.subscribe_state_changes();

    Ok((peer, new_monitor, state_rx))
}

#[allow(clippy::too_many_lines)]
async fn create_offer(state: Arc<AppState>) -> Result<()> {
    println!("📝 Creating WebRTC offer...");

    let (peer, new_monitor, mut state_rx) = setup_peer_connection().await?;

    let state_clone = Arc::clone(&state);
    let offer_tx = state.offer_tx.clone();
    let mut ws_connect_rx = state.ws_connect_tx.subscribe();

    // Store peer and monitor
    *state.peer.lock().await = Some(peer);
    *state.network_monitor.lock().await = new_monitor;

    // Spawn task to handle connection state changes
    let current_state_mutex = Arc::clone(&state.current_state);
    tokio::spawn(async move {
        let mut last_rtt: Option<u64> = None;
        let mut current_rtc_state =
            dropped_transcript_lib::webrtc_peer::RTCPeerConnectionState::New;

        loop {
            tokio::select! {
                // Handle connection state changes immediately
                state_result = state_rx.recv() => {
                    if let Ok(peer_state) = state_result {
                        use dropped_transcript_lib::webrtc_peer::RTCPeerConnectionState;

                        // Track current state locally and update shared state
                        current_rtc_state = peer_state;
                        *current_state_mutex.lock().await = peer_state;

                        match peer_state {
                            RTCPeerConnectionState::Connected => {
                                println!("🟢 Connected!");
                            }
                            RTCPeerConnectionState::Disconnected => {
                                println!("🟡 Disconnected (temporary, waiting for recovery...)");
                            }
                            RTCPeerConnectionState::Failed => {
                                println!("🔴 Connection failed (terminal state - triggering full reconnection...)");

                                // Close the old peer connection completely
                                if let Some(old_peer) = state_clone.peer.lock().await.take() {
                                    println!("🗑️  Closing failed peer connection...");
                                    let _ = old_peer.close().await;
                                }

                                // Create a brand new peer connection
                                println!("🔄 Creating new peer connection...");
                                match setup_peer_connection().await {
                                    Ok((new_peer, new_monitor, new_state_rx)) => {
                                        // Update stored peer and monitor
                                        *state_clone.peer.lock().await = Some(new_peer.clone());
                                        *state_clone.network_monitor.lock().await = new_monitor;

                                        // Update the state receiver to monitor the new peer
                                        state_rx = new_state_rx;

                                        // Reset state to New
                                        current_rtc_state = RTCPeerConnectionState::New;
                                        *current_state_mutex.lock().await = RTCPeerConnectionState::New;

                                        // Broadcast new offer to WebSocket clients
                                        if let (Some(sdp), Some(offer_id)) = (
                                            new_peer.get_local_description().await,
                                            new_peer.get_offer_id().await
                                        ) {
                                            let msg = SdpMessage { sdp, offer_id };
                                            let _ = offer_tx.send(msg);
                                            println!("✅ New peer created and offer broadcast to clients");
                                        }
                                    }
                                    Err(e) => {
                                        eprintln!("❌ Failed to create new peer connection: {e}");
                                        break;
                                    }
                                }
                            }
                            _ => {}
                        }
                    } else {
                        break; // Channel closed
                    }
                }
                // Periodically check and display RTT changes
                () = tokio::time::sleep(tokio::time::Duration::from_millis(500)) => {
                    let monitor = state_clone.network_monitor.lock().await.clone();
                    let status = monitor.get_status();

                    if status.connection_ok && status.rtt != last_rtt {
                        if let Some(rtt) = status.rtt {
                            println!("📊 RTT: {rtt}ms");
                        }
                        last_rtt = status.rtt;
                    }
                }
                // Handle WebSocket reconnection (network is healthy)
                _ = ws_connect_rx.recv() => {
                    use dropped_transcript_lib::webrtc_peer::RTCPeerConnectionState;

                    // If WebRTC is disconnected/failed and WebSocket reconnected, trigger ICE restart
                    // Note: By the time WebSocket reconnects, if WebRTC is still Disconnected,
                    // it means old ICE candidates won't work and it needs ICE restart
                    if matches!(current_rtc_state, RTCPeerConnectionState::Disconnected | RTCPeerConnectionState::Failed) {
                        println!("🌐 WebSocket reconnected while WebRTC not connected - triggering ICE restart...");

                        // Trigger ICE restart immediately
                        if let Some(peer) = state_clone.peer.lock().await.as_ref() {
                            match peer.restart_ice().await {
                                Ok(_) => {
                                    println!("✅ ICE restart completed (network confirmed healthy by WebSocket)");

                                    // Broadcast new offer to all WebSocket clients
                                    if let (Some(sdp), Some(offer_id)) = (
                                        peer.get_local_description().await,
                                        peer.get_offer_id().await
                                    ) {
                                        let msg = SdpMessage { sdp, offer_id };
                                        let _ = offer_tx.send(msg);
                                        println!("📡 New offer broadcast to WebSocket clients");
                                    }
                                }
                                Err(e) => eprintln!("❌ Failed to restart ICE: {e}"),
                            }
                        }
                    }
                }
            }
        }
    });

    println!("✅ Offer created successfully");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = CliArguments::parse();

    println!("🚀 Dropped Transcript - WebRTC Peer Server");
    println!("==========================================\n");

    // Initial network monitor (will be replaced with fresh one on each reconnection)
    let initial_monitor = Arc::new(NetworkMonitor::new(500));

    // Create broadcast channel for WebSocket signaling
    let (offer_tx, _) = broadcast::channel(16);
    // Create broadcast channel for WebSocket connection events
    let (ws_connect_tx, _) = broadcast::channel(16);

    let app_state = Arc::new(AppState {
        peer: Arc::new(Mutex::new(None)),
        network_monitor: Arc::new(Mutex::new(initial_monitor)),
        offer_tx,
        ws_connect_tx,
        current_state: Arc::new(Mutex::new(
            dropped_transcript_lib::webrtc_peer::RTCPeerConnectionState::New,
        )),
    });

    create_offer(Arc::clone(&app_state)).await?;

    let cors = CorsLayer::new()
        .allow_origin("http://localhost:1420".parse::<HeaderValue>()?)
        .allow_origin("tauri://localhost".parse::<HeaderValue>()?)
        .allow_origin("http://tauri.localhost".parse::<HeaderValue>()?)
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::POST])
        .allow_headers(Any);

    let app = Router::new()
        .route("/ws", get(websocket_handler))
        .layer(cors)
        .with_state(Arc::clone(&app_state));

    let bind_address = format!("{}:{}", args.host, args.port);
    println!("🌐 Starting server on http://{bind_address}");
    println!("\n📋 Available endpoints:");
    println!("  WS   ws://{bind_address}/ws - WebSocket signaling");
    println!("\n⏳ Waiting for clients to connect...");
    println!("   (Press Ctrl+C to exit)\n");

    let listener = tokio::net::TcpListener::bind(&bind_address).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
