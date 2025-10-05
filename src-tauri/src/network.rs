use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetworkMode {
    Simulated,
    Real,
}

impl NetworkMode {
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "simulated" => Some(Self::Simulated),
            "real" => Some(Self::Real),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkStatus {
    pub connection_ok: bool,
    pub rtt: Option<u64>,
    pub timestamp: u64,
    pub mode: NetworkMode,
}

pub struct NetworkMonitor {
    status: Arc<Mutex<NetworkStatus>>,
    last_heartbeat: Arc<Mutex<Option<Instant>>>,
    connection_timeout_ms: u64,
    mode: Arc<Mutex<NetworkMode>>,
}

impl NetworkMonitor {
    pub fn new(connection_timeout_ms: u64) -> Self {
        Self {
            status: Arc::new(Mutex::new(NetworkStatus {
                connection_ok: false,
                rtt: None,
                timestamp: current_timestamp_ms(),
                mode: NetworkMode::Simulated,
            })),
            last_heartbeat: Arc::new(Mutex::new(None)),
            connection_timeout_ms,
            mode: Arc::new(Mutex::new(NetworkMode::Simulated)),
        }
    }

    pub fn set_mode(&self, mode: NetworkMode) {
        if let Ok(mut m) = self.mode.lock() {
            *m = mode;
        }
        if let Ok(mut status) = self.status.lock() {
            status.mode = mode;
        }
    }

    pub fn get_mode(&self) -> NetworkMode {
        self.mode
            .lock()
            .map(|m| *m)
            .unwrap_or(NetworkMode::Simulated)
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
        let mode = self.get_mode();
        let Ok(status) = self.status.lock() else {
            return NetworkStatus {
                connection_ok: false,
                rtt: None,
                timestamp: current_timestamp_ms(),
                mode,
            };
        };

        // Only check timeout in Real mode, not in Simulated mode
        // In Simulated mode, the user manually controls connection state
        if mode == NetworkMode::Real && status.connection_ok {
            if let Ok(last_heartbeat) = self.last_heartbeat.lock() {
                if let Some(last_hb) = *last_heartbeat {
                    let elapsed = last_hb.elapsed();
                    if elapsed > Duration::from_millis(self.connection_timeout_ms) {
                        // Connection timed out
                        return NetworkStatus {
                            connection_ok: false,
                            rtt: None,
                            timestamp: current_timestamp_ms(),
                            mode,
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
