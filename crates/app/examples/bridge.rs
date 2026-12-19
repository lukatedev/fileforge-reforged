//! Test-only: serves one service over loopback so the browser tests drive the real engine
//! on temporary data. It is not part of the app.

#[path = "../tests/common/mod.rs"]
mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use serde_json::{Value, json};

const ORIGIN: &str = "http://127.0.0.1:1430";

fn main() {
    let tmp = std::env::temp_dir().join(format!("fileforge-bridge-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let app = common::service(&tmp);
    let port = std::env::args().nth(1).unwrap_or("1431".into());
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
    for stream in listener.incoming().flatten() {
        let mut reader = BufReader::new(stream);
        let mut first = String::new();
        if reader.read_line(&mut first).is_err() {
            continue;
        }
        let mut length = 0;
        let mut ours = false;
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 2 {
            let header = line.to_lowercase();
            if let Some(n) = header.strip_prefix("content-length:") {
                length = n.trim().parse().unwrap_or(0);
            }
            ours |= header.trim_end() == format!("origin: {ORIGIN}");
            line.clear();
        }
        // Any other page open in a browser must not reach the engine.
        if !ours {
            let mut stream = reader.into_inner();
            let _ = write!(
                stream,
                "HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            );
            continue;
        }
        let mut body = vec![0; length];
        if reader.read_exact(&mut body).is_err() {
            continue;
        }
        let request: Value = serde_json::from_slice(&body).unwrap_or_default();
        let method = request["method"].as_str().unwrap_or("");
        let reply = match app.call(method, &request["params"]) {
            Ok(value) => json!({ "ok": value }),
            Err(error) => json!({ "error": error }),
        }
        .to_string();
        let mut stream = reader.into_inner();
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\naccess-control-allow-origin: {ORIGIN}\r\naccess-control-allow-headers: content-type\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
            reply.len()
        );
    }
}
