use anyhow::Result;
use interceptor::registry::Registry;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::{interval, Duration};
use webrtc::api::interceptor_registry::register_default_interceptors;
use webrtc::api::media_engine::MediaEngine;
use webrtc::api::APIBuilder;
use webrtc::data_channel::data_channel_message::DataChannelMessage;
use webrtc::data_channel::RTCDataChannel;
use webrtc::ice_transport::ice_server::RTCIceServer;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::peer_connection::RTCPeerConnection;

use crate::network::NetworkMonitor;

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
}

impl WebRTCPeer {
    pub fn new(network_monitor: Arc<NetworkMonitor>) -> Self {
        Self {
            peer_connection: Arc::new(Mutex::new(None)),
            data_channel: Arc::new(Mutex::new(None)),
            network_monitor,
        }
    }

    pub async fn create_offer(&self) -> Result<String> {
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
        peer_connection.on_peer_connection_state_change(Box::new(
            move |state: RTCPeerConnectionState| {
                let monitor = Arc::clone(&network_monitor);
                Box::pin(async move {
                    match state {
                        RTCPeerConnectionState::Connected => {
                            monitor.mark_connected(0);
                        }
                        RTCPeerConnectionState::Disconnected
                        | RTCPeerConnectionState::Failed
                        | RTCPeerConnectionState::Closed => {
                            monitor.mark_disconnected();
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
        data_channel.on_message(Box::new(move |msg: DataChannelMessage| {
            let monitor = Arc::clone(&network_monitor_msg);
            Box::pin(async move {
                if let Ok(text) = String::from_utf8(msg.data.to_vec()) {
                    Self::handle_heartbeat_message(&monitor, &text);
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
        peer_connection.on_peer_connection_state_change(Box::new(
            move |state: RTCPeerConnectionState| {
                let monitor = Arc::clone(&network_monitor);
                Box::pin(async move {
                    match state {
                        RTCPeerConnectionState::Connected => {
                            monitor.mark_connected(0);
                        }
                        RTCPeerConnectionState::Disconnected
                        | RTCPeerConnectionState::Failed
                        | RTCPeerConnectionState::Closed => {
                            monitor.mark_disconnected();
                        }
                        _ => {}
                    }
                })
            },
        ));

        // Setup data channel handler for incoming channel
        let network_monitor_clone = Arc::clone(&self.network_monitor);
        let data_channel_mutex = Arc::clone(&self.data_channel);

        peer_connection
            .on_data_channel(Box::new(move |dc: Arc<RTCDataChannel>| {
                let monitor = Arc::clone(&network_monitor_clone);
                let dc_mutex = Arc::clone(&data_channel_mutex);
                let dc_clone = Arc::clone(&dc);

                Box::pin(async move {
                    // Store data channel
                    *dc_mutex.lock().await = Some(Arc::clone(&dc));

                    let monitor_open = Arc::clone(&monitor);
                    dc.on_open(Box::new(move || {
                        let m = Arc::clone(&monitor_open);
                        Box::pin(async move {
                            m.mark_connected(0);
                        })
                    }));

                    let monitor_msg = Arc::clone(&monitor);
                    dc_clone.on_message(Box::new(move |msg: DataChannelMessage| {
                        let m = Arc::clone(&monitor_msg);
                        Box::pin(async move {
                            if let Ok(text) = String::from_utf8(msg.data.to_vec()) {
                                Self::handle_heartbeat_message(&m, &text);
                            }
                        })
                    }));
                })
            }))
            ;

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

    pub async fn set_answer(&self, answer_sdp: &str) -> Result<()> {
        let peer_connection = self
            .peer_connection
            .lock()
            .await
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No peer connection"))?
            .clone();

        let answer: RTCSessionDescription = serde_json::from_str(answer_sdp)?;
        peer_connection.set_remote_description(answer).await?;

        Ok(())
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
                timestamp: Self::current_timestamp_ms(),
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
            let now = Self::current_timestamp_ms();
            let rtt = now.saturating_sub(heartbeat.timestamp);
            network_monitor.mark_connected(rtt);
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn current_timestamp_ms() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis().min(u128::from(u64::MAX)) as u64)
            .unwrap_or(0)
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
