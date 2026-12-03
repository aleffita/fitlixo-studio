use std::io::{BufRead, BufReader};
use std::net::{SocketAddr, TcpListener};
use std::sync::mpsc::{self, Receiver};

use serde::{Deserialize, Serialize};

/// Typed telemetry events streamed directly from patched Darner internals over
/// `FITLIXO_TELEMETRY_ADDR` (eliminating fragile CLI text scraping).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum DarnerIpcEvent {
    PreloadScan {
        files: usize,
        bytes: u64,
    },
    ShaderTranslate {
        done: usize,
        total: usize,
        file_idx: usize,
        file_total: usize,
        elapsed_s: f64,
    },
    ShaderTranslateDone {
        done: usize,
        failed: usize,
        elapsed_s: f64,
    },
    PipelineWarm {
        round: u32,
        done: usize,
        total: usize,
        elapsed_s: f64,
    },
    PipelineStore {
        done: usize,
        total: usize,
    },
    PreloadComplete {
        elapsed_s: f64,
    },
    RuntimeState {
        stage: String,
        compact_profile: bool,
        fps_limit: u32,
    },
}

pub struct TelemetryServer {
    addr: SocketAddr,
    rx: Receiver<DarnerIpcEvent>,
}

impl TelemetryServer {
    /// Binds a local ephemeral loopback listener and begins accepting structured
    /// NDJSON telemetry streams from spawned runtime child processes.
    pub fn bind() -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("Failed binding telemetry IPC socket: {e}"))?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("Failed reading telemetry IPC address: {e}"))?;
        let (tx, rx) = mpsc::channel();

        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let tx_conn = tx.clone();
                std::thread::spawn(move || {
                    let reader = BufReader::new(stream);
                    for line in reader.lines().map_while(Result::ok) {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        if let Ok(evt) = serde_json::from_str::<DarnerIpcEvent>(trimmed)
                            && tx_conn.send(evt).is_err()
                        {
                            break;
                        }
                    }
                });
            }
        });

        Ok(Self { addr, rx })
    }

    pub fn addr_string(&self) -> String {
        self.addr.to_string()
    }

    pub fn try_recv(&self) -> Option<DarnerIpcEvent> {
        self.rx.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpStream;

    #[test]
    fn telemetry_ipc_receives_typed_events_without_text_scraping() {
        let srv = TelemetryServer::bind().unwrap();
        let addr = srv.addr_string();
        let mut conn = TcpStream::connect(&addr).unwrap();
        writeln!(
            conn,
            r#"{{"event":"shader_translate","done":1200,"total":26000,"file_idx":42,"file_total":240,"elapsed_s":3.5}}"#
        )
        .unwrap();
        writeln!(
            conn,
            r#"{{"event":"runtime_state","stage":"booted","compact_profile":false,"fps_limit":0}}"#
        )
        .unwrap();
        drop(conn);

        std::thread::sleep(std::time::Duration::from_millis(50));
        let mut events = Vec::new();
        while let Some(ev) = srv.try_recv() {
            events.push(ev);
        }
        assert_eq!(events.len(), 2);
        assert!(matches!(
            events[0],
            DarnerIpcEvent::ShaderTranslate {
                done: 1200,
                total: 26000,
                ..
            }
        ));
    }
}
