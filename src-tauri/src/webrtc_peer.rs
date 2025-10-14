use anyhow::Result;
use interceptor::registry::Registry;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tauri::Emitter;
use tokio::sync::{broadcast, Mutex};
use tokio::time::{interval, Duration};
use uuid::Uuid;
use webrtc::api::interceptor_registry::register_default_interceptors;
use webrtc::api::media_engine::MediaEngine;
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::data_channel::RTCDataChannel;
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::offer_answer_options::RTCOfferOptions;
pub use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::signaling_state::RTCSignalingState;
use webrtc::peer_connection::RTCPeerConnection;

use crate::network::NetworkMonitor;
use crate::utils;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeartbeatMessage {
    pub timestamp: u64,
    pub sequence: u64,
}

#[derive(Clone)]
pub struct WebRTCPeer {
    peer_connection: Arc<Mutex<Option<Arc<RTCPeerConnection>>>>,
    data_channel: Arc<Mutex<Option<Arc<RTCDataChannel>>>>,
    network_monitor: Arc<NetworkMonitor>,
    app_handle: Option<tauri::AppHandle>,
    offer_id: Arc<Mutex<Option<String>>>,
    state_tx: broadcast::Sender<RTCPeerConnectionState>,
}

impl WebRTCPeer {
    #[must_use]
    pub fn new(network_monitor: Arc<NetworkMonitor>) -> Self {
        let (state_tx, _) = broadcast::channel(16);
        Self {
            peer_connection: Arc::new(Mutex::new(None)),
            data_channel: Arc::new(Mutex::new(None)),
            network_monitor,
            app_handle: None,
            offer_id: Arc::new(Mutex::new(None)),
            state_tx,
        }
    }

    #[must_use]
    pub fn with_app_handle(
        network_monitor: Arc<NetworkMonitor>,
        app_handle: tauri::AppHandle,
    ) -> Self {
        let (state_tx, _) = broadcast::channel(16);
        Self {
            peer_connection: Arc::new(Mutex::new(None)),
            data_channel: Arc::new(Mutex::new(None)),
            network_monitor,
            app_handle: Some(app_handle),
            offer_id: Arc::new(Mutex::new(None)),
            state_tx,
        }
    }

    /// Subscribe to connection state changes
    #[must_use]
    pub fn subscribe_state_changes(&self) -> broadcast::Receiver<RTCPeerConnectionState> {
        self.state_tx.subscribe()
    }

    fn emit_status(&self) {
        if let Some(app) = &self.app_handle {
            let status = self.network_monitor.get_status();
            let _ = app.emit("network-status-update", &status);
        }
    }

    pub async fn create_offer(&self) -> Result<String> {
        // Generate a new offer ID
        let new_offer_id = Uuid::new_v4().to_string();
        *self.offer_id.lock().await = Some(new_offer_id.clone());

        // Create MediaEngine and API
        let mut m = MediaEngine::default();
        let mut registry = Registry::new();
        registry = register_default_interceptors(registry, &mut m)?;

        let api = APIBuilder::new()
            .with_media_engine(m)
            .with_interceptor_registry(registry)
            .build();

        // Configure ICE servers (STUN)
        let config = RTCConfiguration {
            ice_servers: vec![RTCIceServer {
                urls: vec!["stun:stun.l.google.com:19302".to_owned()],
                ..Default::default()
            }],
            ..Default::default()
        };

        // Create peer connection
        let peer_connection = Arc::new(api.new_peer_connection(config).await?);

        // Setup connection state handler
        let network_monitor = Arc::clone(&self.network_monitor);
        let peer_clone = self.clone();
        peer_connection.on_peer_connection_state_change(Box::new(
            move |state: RTCPeerConnectionState| {
                let monitor = Arc::clone(&network_monitor);
                let peer = peer_clone.clone();
                Box::pin(async move {
                    // Broadcast state change to subscribers
                    let _ = peer.state_tx.send(state);

                    match state {
                        RTCPeerConnectionState::Connected => {
                            println!("✅ WebRTC peer connected");
                            monitor.mark_connected(0);
                            peer.emit_status();
                        }
                        RTCPeerConnectionState::Disconnected => {
                            println!("⚠️  WebRTC peer disconnected (temporary)");
                            monitor.mark_disconnected();
                            peer.emit_status();
                        }
                        RTCPeerConnectionState::Failed => {
                            println!("❌ WebRTC peer failed (terminal state)");
                            monitor.mark_disconnected();
                            peer.emit_status();
                        }
                        RTCPeerConnectionState::Closed => {
                            println!("🔒 WebRTC peer closed");
                            monitor.mark_disconnected();
                            peer.emit_status();
                        }
                        _ => {}
                    }
                })
            },
        ));

        // Create data channel
        let data_channel = peer_connection
            .create_data_channel("heartbeat", None)
            .await?;

        // Setup data channel handlers
        let network_monitor_clone = Arc::clone(&self.network_monitor);
        let data_channel_clone = Arc::clone(&data_channel);

        data_channel.on_open(Box::new(move || {
            let monitor = Arc::clone(&network_monitor_clone);
            let dc = Arc::clone(&data_channel_clone);
            Box::pin(async move {
                monitor.mark_connected(0);
                // Start heartbeat sender
                tokio::spawn(async move {
                    Self::heartbeat_sender(dc).await;
                });
            })
        }));

        let network_monitor_msg = Arc::clone(&self.network_monitor);
        let peer_msg = self.clone();
        data_channel.on_message(Box::new(move |msg: DataChannelMessage| {
            let monitor = Arc::clone(&network_monitor_msg);
            let peer = peer_msg.clone();
            Box::pin(async move {
                if let Ok(text) = String::from_utf8(msg.data.to_vec()) {
                    Self::handle_heartbeat_message(&monitor, &text);
                    peer.emit_status();
                }
            })
        }));

        // Store references
        *self.data_channel.lock().await = Some(data_channel);
        *self.peer_connection.lock().await = Some(Arc::clone(&peer_connection));

        // Create offer
        let offer = peer_connection.create_offer(None).await?;
        peer_connection.set_local_description(offer).await?;

        // Wait for ICE gathering to complete
        let mut gathering_complete = peer_connection.gathering_complete_promise().await;
        let _ = gathering_complete.recv().await;

        // Get local description
        let local_desc = peer_connection
            .local_description()
            .await
            .ok_or_else(|| anyhow::anyhow!("No local description"))?;

        Ok(serde_json::to_string(&local_desc)?)
    }

    pub async fn create_answer(&self, offer_sdp: &str) -> Result<String> {
        // Create MediaEngine and API
        let mut m = MediaEngine::default();
        let mut registry = Registry::new();
        registry = register_default_interceptors(registry, &mut m)?;

        let api = APIBuilder::new()
            .with_media_engine(m)
            .with_interceptor_registry(registry)
            .build();

        // Configure ICE servers
        let config = RTCConfiguration {
            ice_servers: vec![RTCIceServer {
                urls: vec!["stun:stun.l.google.com:19302".to_owned()],
                ..Default::default()
            }],
            ..Default::default()
        };

        // Create peer connection
        let peer_connection = Arc::new(api.new_peer_connection(config).await?);

        // Setup connection state handler
        let network_monitor = Arc::clone(&self.network_monitor);
        let peer_clone = self.clone();
        peer_connection.on_peer_connection_state_change(Box::new(
            move |state: RTCPeerConnectionState| {
                let monitor = Arc::clone(&network_monitor);
                let peer = peer_clone.clone();
                Box::pin(async move {
                    // Broadcast state change to subscribers
                    let _ = peer.state_tx.send(state);

                    match state {
                        RTCPeerConnectionState::Connected => {
                            println!("✅ WebRTC peer connected");
                            monitor.mark_connected(0);
                            peer.emit_status();
                        }
                        RTCPeerConnectionState::Disconnected => {
                            println!("⚠️  WebRTC peer disconnected (temporary)");
                            monitor.mark_disconnected();
                            peer.emit_status();
                        }
                        RTCPeerConnectionState::Failed => {
                            println!("❌ WebRTC peer failed (terminal state)");
                            monitor.mark_disconnected();
                            peer.emit_status();
                        }
                        RTCPeerConnectionState::Closed => {
                            println!("🔒 WebRTC peer closed");
                            monitor.mark_disconnected();
                            peer.emit_status();
                        }
                        _ => {}
                    }
                })
            },
        ));

        // Setup data channel handler for incoming channel
        let network_monitor_clone = Arc::clone(&self.network_monitor);
        let data_channel_mutex = Arc::clone(&self.data_channel);
        let peer_dc = self.clone();

        peer_connection.on_data_channel(Box::new(move |dc: Arc<RTCDataChannel>| {
            let monitor = Arc::clone(&network_monitor_clone);
            let dc_mutex = Arc::clone(&data_channel_mutex);
            let dc_clone = Arc::clone(&dc);
            let peer_clone = peer_dc.clone();

            Box::pin(async move {
                // Store data channel
                *dc_mutex.lock().await = Some(Arc::clone(&dc));

                let monitor_open = Arc::clone(&monitor);
                let peer_open = peer_clone.clone();
                dc.on_open(Box::new(move || {
                    let m = Arc::clone(&monitor_open);
                    let p = peer_open.clone();
                    Box::pin(async move {
                        m.mark_connected(0);
                        p.emit_status();
                    })
                }));

                let monitor_msg = Arc::clone(&monitor);
                let peer_msg = peer_clone.clone();
                dc_clone.on_message(Box::new(move |msg: DataChannelMessage| {
                    let m = Arc::clone(&monitor_msg);
                    let p = peer_msg.clone();
                    Box::pin(async move {
                        if let Ok(text) = String::from_utf8(msg.data.to_vec()) {
                            Self::handle_heartbeat_message(&m, &text);
                            p.emit_status();
                        }
                    })
                }));
            })
        }));

        // Store peer connection
        *self.peer_connection.lock().await = Some(Arc::clone(&peer_connection));

        // Set remote description
        let offer: RTCSessionDescription = serde_json::from_str(offer_sdp)?;
        peer_connection.set_remote_description(offer).await?;

        // Create answer
        let answer = peer_connection.create_answer(None).await?;
        peer_connection.set_local_description(answer).await?;

        // Wait for ICE gathering
        let mut gathering_complete = peer_connection.gathering_complete_promise().await;
        let _ = gathering_complete.recv().await;

        // Get local description
        let local_desc = peer_connection
            .local_description()
            .await
            .ok_or_else(|| anyhow::anyhow!("No local description"))?;

        Ok(serde_json::to_string(&local_desc)?)
    }

    pub async fn set_answer(&self, answer_sdp: &str, answer_offer_id: &str) -> Result<()> {
        // Validate offer ID
        let current_offer_id = self.offer_id.lock().await;
        let expected_id = current_offer_id
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No offer has been created yet"))?;

        if expected_id != answer_offer_id {
            return Err(anyhow::anyhow!(
                "Offer ID mismatch: expected {expected_id}, got {answer_offer_id}"
            ));
        }

        let peer_connection = self
            .peer_connection
            .lock()
            .await
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No peer connection"))?
            .clone();

        // Check signaling state
        let signaling_state = peer_connection.signaling_state();
        if signaling_state != RTCSignalingState::HaveLocalOffer {
            return Err(anyhow::anyhow!(
                "Invalid signaling state: {signaling_state:?}. Expected HaveLocalOffer. Peer connection may already be established or answer already set."
            ));
        }

        let answer: RTCSessionDescription = serde_json::from_str(answer_sdp)?;
        peer_connection.set_remote_description(answer).await?;

        Ok(())
    }

    pub async fn get_offer_id(&self) -> Option<String> {
        self.offer_id.lock().await.clone()
    }

    /// Restart ICE negotiation on an existing peer connection
    /// This is the proper way to handle reconnection without destroying the peer
    pub async fn restart_ice(&self) -> Result<String> {
        // Generate a new offer ID for this ICE restart
        let new_offer_id = Uuid::new_v4().to_string();
        *self.offer_id.lock().await = Some(new_offer_id.clone());

        let peer_connection = self
            .peer_connection
            .lock()
            .await
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No peer connection"))?
            .clone();

        // Create offer with ICE restart enabled
        let offer = peer_connection
            .create_offer(Some(RTCOfferOptions {
                ice_restart: true,
                voice_activity_detection: false,
            }))
            .await?;

        peer_connection.set_local_description(offer).await?;

        // Wait for ICE gathering to complete
        let mut gathering_complete = peer_connection.gathering_complete_promise().await;
        let _ = gathering_complete.recv().await;

        // Get local description
        let local_desc = peer_connection
            .local_description()
            .await
            .ok_or_else(|| anyhow::anyhow!("No local description"))?;

        Ok(serde_json::to_string(&local_desc)?)
    }

    /// Handle a new offer on an existing peer connection (for ICE restart)
    /// This is used by the answerer side when receiving ICE restarted offers
    pub async fn handle_new_offer(&self, offer_sdp: &str) -> Result<String> {
        let peer_connection = self
            .peer_connection
            .lock()
            .await
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No peer connection"))?
            .clone();

        // Set remote description with the new offer
        let offer: RTCSessionDescription = serde_json::from_str(offer_sdp)?;
        peer_connection.set_remote_description(offer).await?;

        // Create answer
        let answer = peer_connection.create_answer(None).await?;
        peer_connection.set_local_description(answer).await?;

        // Wait for ICE gathering
        let mut gathering_complete = peer_connection.gathering_complete_promise().await;
        let _ = gathering_complete.recv().await;

        // Get local description
        let local_desc = peer_connection
            .local_description()
            .await
            .ok_or_else(|| anyhow::anyhow!("No local description"))?;

        Ok(serde_json::to_string(&local_desc)?)
    }

    /// Get the local SDP description (offer or answer) as JSON string
    pub async fn get_local_description(&self) -> Option<String> {
        let peer_connection = self.peer_connection.lock().await;
        let pc = peer_connection.as_ref()?;
        let local_desc = pc.local_description().await?;
        serde_json::to_string(&local_desc).ok()
    }

    async fn heartbeat_sender(data_channel: Arc<RTCDataChannel>) {
        let mut ticker = interval(Duration::from_millis(100)); // Send heartbeat every 100ms
        let mut sequence = 0u64;

        loop {
            ticker.tick().await;

            if data_channel.ready_state()
                != webrtc::data_channel::data_channel_state::RTCDataChannelState::Open
            {
                break;
            }

            let heartbeat = HeartbeatMessage {
                timestamp: utils::current_timestamp_ms(),
                sequence,
            };

            if let Ok(json) = serde_json::to_string(&heartbeat) {
                if data_channel.send_text(json).await.is_err() {
                    break;
                }
                sequence += 1;
            }
        }
    }

    fn handle_heartbeat_message(network_monitor: &NetworkMonitor, message: &str) {
        // Parse heartbeat message
        if let Ok(heartbeat) = serde_json::from_str::<HeartbeatMessage>(message) {
            // Calculate RTT (this is received heartbeat, so RTT is time since it was sent)
            let now = utils::current_timestamp_ms();
            let rtt = now.saturating_sub(heartbeat.timestamp);
            network_monitor.mark_connected(rtt);
        }
    }

    pub async fn close(&self) -> Result<()> {
        // Close data channel
        if let Some(dc) = self.data_channel.lock().await.take() {
            dc.close().await?;
        }

        // Close peer connection
        if let Some(pc) = self.peer_connection.lock().await.take() {
            pc.close().await?;
        }

        Ok(())
    }
}
