use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Duration,
};

use tungstenite::Message;
use vastu_serve::{ServeOptions, Watcher, serve};
use vastu_viewer::{Patch, decode_scene, encode_patch, encode_scene};

fn get(host: &str, path: &str, extra: &str) -> (String, Vec<u8>) {
    let mut client = TcpStream::connect(host).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    write!(client, "GET {path} HTTP/1.1\r\nHost: {host}\r\n{extra}\r\n").unwrap();
    let mut reader = BufReader::new(client);
    let mut headers = String::new();
    loop {
        let before = headers.len();
        assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
        if &headers[before..] == "\r\n" {
            break;
        }
    }
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).unwrap();
    (headers, bytes)
}

#[test]
fn serves_page_binary_assets_scene_and_broadcasts_patch() {
    let bytes = encode_scene(&Default::default(), ".").unwrap();
    let handle = serve(bytes.clone(), ServeOptions::default()).unwrap();
    let address = handle.url().strip_prefix("http://").unwrap().to_owned();
    let host = address.as_str();
    assert!(host.starts_with("127.0.0.1:"));
    let (head, body) = get(host, "/", "");
    assert!(head.starts_with("HTTP/1.1 200"));
    assert!(String::from_utf8(body).unwrap().contains("<canvas"));
    assert!(get(host, "/missing", "").0.starts_with("HTTP/1.1 404"));
    assert!(
        get(host, "/", "Origin: https://example.com\r\n")
            .0
            .starts_with("HTTP/1.1 403")
    );
    let (head, body) = get(host, "/viewer_bg.wasm", "");
    assert!(head.contains("Content-Encoding: gzip") && body.starts_with(&[0x1f, 0x8b]));
    assert!(
        get(host, "/viewer.js", "")
            .1
            .starts_with(b"let wasm_bindgen")
    );
    let (head, actual) = get(host, "/scene.vscn", "");
    assert!(head.contains("X-Vastu-Revision: 0"));
    assert_eq!(actual, bytes);

    let connect = |path: &str| {
        let stream = TcpStream::connect(host).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        let (client, response) = tungstenite::client(format!("ws://{host}{path}"), stream).unwrap();
        assert_eq!(response.status(), 101);
        client
    };
    let mut client = connect("/ws");
    let mut synced = connect("/ws?sync=1");
    let patch = encode_patch(&Patch::default()).unwrap();
    handle.push_patch(patch.clone()).unwrap();
    assert_eq!(
        client.read().unwrap(),
        Message::Binary(patch.clone().into())
    );
    assert_eq!(synced.read().unwrap(), Message::Text("1".into()));
    assert_eq!(synced.read().unwrap(), Message::Binary(patch.into()));
    let (head, actual) = get(host, "/scene.vscn", "");
    assert!(head.contains("X-Vastu-Revision: 1"));
    assert_eq!(decode_scene(&actual).unwrap().scene, Default::default());
    client.close(None).unwrap();
    synced.close(None).unwrap();
    handle.shutdown().unwrap();
    assert!(TcpStream::connect(host).is_err());
}

#[test]
fn watcher_debounces_sorted_paths_and_reports_removals() {
    let dir = std::env::temp_dir().join(format!("vastu-watch-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let a = dir.join("a");
    let b = dir.join("b");
    let (sender, receiver) = std::sync::mpsc::channel();
    let watcher = Watcher::new([b.clone(), a.clone(), b.clone()], move |result| {
        sender.send(result).unwrap();
    })
    .unwrap();
    std::fs::write(&a, "first").unwrap();
    std::fs::write(&b, "second").unwrap();
    let observed = receiver
        .recv_timeout(Duration::from_secs(3))
        .unwrap()
        .unwrap();
    assert_eq!(observed, vec![a.clone(), b.clone()]);
    std::fs::remove_file(&a).unwrap();
    assert_eq!(
        receiver
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap(),
        vec![a]
    );
    watcher.shutdown().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    assert!(Watcher::new([], |_| {}).is_err());
}

/// Regression: on macOS accepted sockets inherited non-blocking mode from the
/// listener, so responses larger than the socket buffer were cut off with
/// WouldBlock when the client did not read immediately (the 1.1 MB viewer wasm
/// arrived truncated in Chrome).
#[test]
fn large_responses_arrive_complete_for_slow_readers() {
    let bytes = encode_scene(&Default::default(), ".").unwrap();
    let handle = serve(bytes, ServeOptions::default()).unwrap();
    let host = handle.url().strip_prefix("http://").unwrap().to_owned();
    let mut client = TcpStream::connect(&host).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        client,
        "GET /viewer_bg.wasm HTTP/1.1\r\nHost: {host}\r\n\r\n"
    )
    .unwrap();
    // Let the server fill the socket buffer before we start reading.
    std::thread::sleep(Duration::from_millis(500));
    let mut reader = BufReader::new(client);
    let mut headers = String::new();
    loop {
        let before = headers.len();
        assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
        if &headers[before..] == "\r\n" {
            break;
        }
    }
    let length: usize = headers
        .lines()
        .find_map(|line| line.strip_prefix("Content-Length: "))
        .expect("Content-Length header")
        .trim()
        .parse()
        .unwrap();
    assert!(
        length > 512 * 1024,
        "wasm should be larger than a socket buffer"
    );
    let mut body = Vec::new();
    reader.read_to_end(&mut body).unwrap();
    assert_eq!(body.len(), length);
}
