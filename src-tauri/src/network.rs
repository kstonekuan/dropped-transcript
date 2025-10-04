use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkStatus {
    pub connection_ok: bool,
    pub rtt: Option<u64>,
    pub timestamp: u64,
}

pub struct NetworkMonitor {
    status: Arc<Mutex<NetworkStatus>>,
    last_heartbeat: Arc<Mutex<Option<Instant>>>,
    connection_timeout_ms: u64,
}

impl NetworkMonitor {
    pub fn new(connection_timeout_ms: u64) -> Self {
        Self {
            status: Arc::new(Mutex::new(NetworkStatus {
                connection_ok: false,
                rtt: None,
                timestamp: current_timestamp_ms(),
            })),
            last_heartbeat: Arc::new(Mutex::new(None)),
            connection_timeout_ms,
        }
    }

    pub fn update_status(&self, connection_ok: bool, rtt: Option<u64>) {
        if let Ok(mut status) = self.status.lock() {
            status.connection_ok = connection_ok;
            status.rtt = rtt;
            status.timestamp = current_timestamp_ms();

            if connection_ok {
                if let Ok(mut last_heartbeat) = self.last_heartbeat.lock() {
                    *last_heartbeat = Some(Instant::now());
                }
            }
        }
    }

    pub fn get_status(&self) -> NetworkStatus {
        let Ok(status) = self.status.lock() else {
            return NetworkStatus {
                connection_ok: false,
                rtt: None,
                timestamp: current_timestamp_ms(),
            };
        };

        // Check if connection timed out
        if status.connection_ok {
            if let Ok(last_heartbeat) = self.last_heartbeat.lock() {
                if let Some(last_hb) = *last_heartbeat {
                    let elapsed = last_hb.elapsed();
                    if elapsed > Duration::from_millis(self.connection_timeout_ms) {
                        // Connection timed out
                        return NetworkStatus {
                            connection_ok: false,
                            rtt: None,
                            timestamp: current_timestamp_ms(),
                        };
                    }
                }
            }
        }

        status.clone()
    }

    pub fn mark_connected(&self, rtt: u64) {
        self.update_status(true, Some(rtt));
    }

    pub fn mark_disconnected(&self) {
        self.update_status(false, None);
    }

    pub fn simulate_heartbeat(&self, rtt: u64) {
        self.mark_connected(rtt);
    }
}

#[allow(clippy::cast_possible_truncation)]
fn current_timestamp_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}

impl Default for NetworkMonitor {
    fn default() -> Self {
        Self::new(500) // 500ms timeout
    }
}
