use reqwest::{blocking::Client, redirect::Policy, Url};
use serde_json::Value;
use std::{
    fs::File,
    io::Read,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::Path,
    thread,
    time::Duration,
};

const LIMIT: u64 = 16 * 1024;
const MAX_BODY: usize = 8 * 1024;
const PATH: &str = "/dsh-clean-desktop-shell/decide";

fn bridge_url(raw: &str) -> Option<Url> {
    let mut url = Url::parse(raw).ok()?;
    if url.scheme() != "http"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let host = url
        .host_str()?
        .trim_start_matches('[')
        .trim_end_matches(']');
    if host != "localhost"
        && !host
            .parse::<IpAddr>()
            .ok()
            .is_some_and(|ip| ip.is_loopback())
    {
        return None;
    }
    let path = format!("{}{}", url.path().trim_end_matches('/'), PATH);
    url.set_path(&path);
    Some(url)
}

fn retry(
    kind: &str,
    open: impl Fn(),
    ready: impl Fn() -> bool,
    mut send: impl FnMut() -> usize,
    mut sleep: impl FnMut(),
) -> usize {
    let attempts = if kind == "reload" { 30 } else { 20 };
    for i in 0..attempts {
        if i > 0 {
            sleep();
        }
        if !ready() {
            continue;
        }
        let delivered = send();
        if delivered > 0 {
            return delivered;
        }
        if i == 0 && (kind == "approve" || kind == "answer") {
            open();
        }
    }
    0
}

fn send(home: &Path, body: &[u8]) -> usize {
    let mut raw = Vec::new();
    let Ok(file) = File::open(home.join("desktop-shell-bridge.json")) else {
        return 0;
    };
    if file.take(LIMIT + 1).read_to_end(&mut raw).is_err() || raw.len() as u64 > LIMIT {
        return 0;
    }
    let Ok(info) = serde_json::from_slice::<Value>(&raw) else {
        return 0;
    };
    let Some(token) = info["token"].as_str().filter(|s| !s.is_empty()) else {
        return 0;
    };
    let Some(url) = info["url"].as_str().and_then(bridge_url) else {
        return 0;
    };
    let port = url.port_or_known_default().unwrap_or(80);
    let Ok(client) = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_millis(1500))
        .resolve("localhost", SocketAddr::from((Ipv4Addr::LOCALHOST, port)))
        .build()
    else {
        return 0;
    };
    let Ok(response) = client
        .post(url)
        .header("x-shell-token", token)
        .header("content-type", "application/json")
        .body(body.to_vec())
        .send()
    else {
        return 0;
    };
    if !response.status().is_success() {
        return 0;
    }
    let mut data = Vec::new();
    if response.take(LIMIT + 1).read_to_end(&mut data).is_err() || data.len() as u64 > LIMIT {
        return 0;
    }
    serde_json::from_slice::<Value>(&data)
        .ok()
        .and_then(|v| v["delivered"].as_u64())
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0)
}

/// Deliver a decision to local browser pages, returning the number reached.
pub fn deliver(home: &Path, payload: Value, open: impl Fn(), ready: impl Fn() -> bool) -> usize {
    let kind = payload.get("type").and_then(Value::as_str).unwrap_or("");
    if !matches!(kind, "goto" | "approve" | "answer" | "reload") {
        return 0;
    }
    let Ok(body) = serde_json::to_vec(&payload) else {
        return 0;
    };
    if body.len() > MAX_BODY {
        return 0;
    }
    retry(
        kind,
        open,
        ready,
        || send(home, &body),
        || thread::sleep(Duration::from_millis(500)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn posts_authenticated_frame_to_local_host() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
        };
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = socket.local_addr().unwrap();
        let home =
            std::env::temp_dir().join(format!("dsh-bridge-{}-{}", std::process::id(), addr.port()));
        std::fs::create_dir_all(&home).unwrap();
        let handshake = serde_json::json!({"url":format!("http://{addr}"),"token":"test-only"});
        std::fs::write(
            home.join("desktop-shell-bridge.json"),
            handshake.to_string(),
        )
        .unwrap();
        let payload = serde_json::json!({"type":"approve","sessionId":"abc","decision":"reject"});
        let body = payload.to_string();
        let client_home = home.clone();
        let client = thread::spawn(move || send(&client_home, body.as_bytes()));
        socket.set_nonblocking(true).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        let mut stream = loop {
            match socket.accept() {
                Ok((stream, _)) => break stream,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && std::time::Instant::now() < deadline =>
                {
                    thread::yield_now()
                }
                Err(e) => panic!("no loopback connection: {e}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut reader = BufReader::new(&stream);
        let headers = reader
            .by_ref()
            .lines()
            .map(|l| l.unwrap())
            .take_while(|l| !l.is_empty())
            .collect::<Vec<_>>();
        assert_eq!(headers[0], format!("POST {PATH} HTTP/1.1"));
        assert!(headers
            .iter()
            .any(|h| h.eq_ignore_ascii_case("x-shell-token: test-only")));
        let mut input = vec![0; payload.to_string().len()];
        reader.read_exact(&mut input).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&input).unwrap(), payload);
        let result = serde_json::json!({"delivered":2}).to_string();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{result}",
            result.len()
        )
        .unwrap();
        assert_eq!(client.join().unwrap(), 2);
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn goto_waits_for_foreground_and_never_reopens() {
        let checks = Cell::new(0);
        let sends = Cell::new(0);
        let result = retry(
            "goto",
            || panic!("already opened"),
            || {
                checks.set(checks.get() + 1);
                checks.get() > 1
            },
            || {
                sends.set(sends.get() + 1);
                1
            },
            || {},
        );
        assert_eq!((result, checks.get(), sends.get()), (1, 2, 1));
    }

    #[test]
    fn approve_opens_only_after_failed_send() {
        let opened = Cell::new(0);
        let sends = Cell::new(0);
        let result = retry(
            "approve",
            || opened.set(opened.get() + 1),
            || true,
            || {
                sends.set(sends.get() + 1);
                if sends.get() == 1 {
                    assert_eq!(opened.get(), 0);
                    0
                } else {
                    1
                }
            },
            || {},
        );
        assert_eq!((result, sends.get(), opened.get()), (1, 2, 1));
    }

    #[test]
    fn reload_never_opens_and_attempts_thirty_times() {
        let opened = Cell::new(0);
        let sends = Cell::new(0);
        let result = retry(
            "reload",
            || opened.set(opened.get() + 1),
            || true,
            || {
                sends.set(sends.get() + 1);
                0
            },
            || {},
        );
        assert_eq!((result, sends.get(), opened.get()), (0, 30, 0));
    }

    #[test]
    fn permits_only_loopback_http_without_credentials() {
        assert!(bridge_url("http://127.0.0.1:1234").is_some());
        assert!(bridge_url("http://[::1]:1234").is_some());
        assert!(bridge_url("http://localhost:1234").is_some());
        assert!(bridge_url("https://127.0.0.1:1234").is_none());
        assert!(bridge_url("http://localhost.evil.test:1234").is_none());
        assert!(bridge_url("http://evil@localhost:1234").is_none());
    }
}
