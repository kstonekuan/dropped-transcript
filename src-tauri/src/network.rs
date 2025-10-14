use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::utils;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetworkMode {
    Simulated,
    Real,
}

impl std::str::FromStr for NetworkMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "simulated" => Ok(Self::Simulated),
            "real" => Ok(Self::Real),
            _ => Err(format!("Invalid network mode: {s}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkStatus {
    pub connection_ok: bool,
    pub rtt: Option<u64>,
    pub timestamp: u64,
}

/// Internal state containing primitive values
struct NetworkState {
    connection_ok: bool,
    last_rtt: Option<u64>,
    last_heartbeat: Option<Instant>,
}

pub struct NetworkMonitor {
    state: Arc<Mutex<NetworkState>>,
    connection_timeout_ms: u64,
    mode: Arc<Mutex<NetworkMode>>,
}

impl NetworkMonitor {
    #[must_use]
    pub fn new(connection_timeout_ms: u64) -> Self {
        Self {
            state: Arc::new(Mutex::new(NetworkState {
                connection_ok: false,
                last_rtt: None,
                last_heartbeat: None,
            })),
            connection_timeout_ms,
            mode: Arc::new(Mutex::new(NetworkMode::Simulated)),
        }
    }

    pub fn set_mode(&self, mode: NetworkMode) {
        if let Ok(mut m) = self.mode.lock() {
            *m = mode;
        }
    }

    #[must_use]
    pub fn get_mode(&self) -> NetworkMode {
        self.mode
            .lock()
            .map(|m| *m)
            .unwrap_or(NetworkMode::Simulated)
    }

    pub fn update_status(&self, connection_ok: bool, rtt: Option<u64>) {
        if let Ok(mut state) = self.state.lock() {
            state.connection_ok = connection_ok;
            state.last_rtt = rtt;
            if connection_ok {
                state.last_heartbeat = Some(Instant::now());
            }
        }
    }

    #[must_use]
    pub fn get_status(&self) -> NetworkStatus {
        let mode = self.get_mode();
        let Ok(state) = self.state.lock() else {
            return NetworkStatus {
                connection_ok: false,
                rtt: None,
                timestamp: utils::current_timestamp_ms(),
            };
        };

        // Compute connection_ok: check timeout in Real mode
        // In Simulated mode, the user manually controls connection state
        let connection_ok = if mode == NetworkMode::Real && state.connection_ok {
            if let Some(last_hb) = state.last_heartbeat {
                last_hb.elapsed() <= Duration::from_millis(self.connection_timeout_ms)
            } else {
                false
            }
        } else {
            state.connection_ok
        };

        NetworkStatus {
            connection_ok,
            rtt: state.last_rtt,
            timestamp: utils::current_timestamp_ms(),
        }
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

impl Default for NetworkMonitor {
    fn default() -> Self {
        Self::new(500) // 500ms timeout
    }
}
