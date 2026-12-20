use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};
use vastu_viewer::{ViewerScene, decode_scene};

const SMALL: &str = "world.name='viewer'\n[[structure]]\nid='a'\nkind='box'\nsize=[2,2,2]\n";
const BOX_B: &str = "[[structure]]\nid='b'\nkind='box'\nsize=[1,1,1]\nposition=[4,0,0]\n";
const TIMEOUT: Duration = Duration::from_secs(5);

struct World(PathBuf);

impl World {
    fn new(name: &str, sources: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("vastu-cli-viewer-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let world = Self(dir);
        world.write("build.toml", sources);
        world
    }

    fn write(&self, path: &str, text: &str) {
        fs::write(self.0.join(path), text).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vastu"));
        command.current_dir(&self.0).args(args);
        command
    }

    fn run(&self, args: &[&str], status: i32) -> Value {
        let output = self.command(args).output().unwrap();
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.code(), Some(status), "{report}");
        assert_eq!(report["schema_version"], 1);
        assert_eq!(report["command"], args[0]);
        assert_eq!(report["ok"], status == 0);
        report
    }
}

impl Drop for World {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn share_writes_offline_html_and_size_breakdown() {
    let world = World::new("share", SMALL);
    let report = world.run(
        &["share", "--out", "delivery/demo.html", "--quality", "low"],
        0,
    );
    let html = fs::read_to_string(world.0.join("delivery/demo.html")).unwrap();
    assert_eq!(report["bytes"], html.len());
    assert_eq!(report["max_mb"], 50);
    assert!(html.len() < 50_000_000);
    assert!(html.contains("connect-src 'none'"));
    let mut content = html.as_str();
    while let Some((before, comment)) = content.split_once("<!--") {
        assert!(!before.contains("http://") && !before.contains("https://"));
        content = comment.split_once("-->").unwrap().1;
    }
    assert!(!content.contains("http://") && !content.contains("https://"));
    let parts: Vec<_> = report["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|part| part["bytes"].as_u64().unwrap())
        .collect();
    assert_eq!(parts.iter().sum::<u64>(), html.len() as u64);
    assert!(parts.windows(2).all(|pair| pair[0] >= pair[1]));
    let failed = world.run(&["share", "--out", "delivery"], 4);
    assert_eq!(failed["diagnostics"][0]["code"], "E-ENV-001");
    world.run(&["share", "--out", "bad.html", "--quality", "unknown"], 2);
}

#[test]
fn share_rejects_files_over_budget() {
    let world = World::new(
        "share-budget",
        &format!("{SMALL}\n[[material]]\nid='marble'\nbase_color_texture='noise.png'\n"),
    );
    let assets = world.0.join(".vastu/library");
    fs::create_dir_all(&assets).unwrap();
    let mut seed = 1_u32;
    let pixels: Vec<_> = (0..640 * 640 * 4)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        })
        .collect();
    image::RgbaImage::from_raw(640, 640, pixels)
        .unwrap()
        .save(assets.join("noise.png"))
        .unwrap();
    let failed = world.run(
        &[
            "share",
            "--out",
            "big.html",
            "--max-mb",
            "1",
            "--quality",
            "high",
        ],
        2,
    );
    assert_eq!(failed["diagnostics"][0]["code"], "E-SHARE-SIZE");
    assert!(
        failed["diagnostics"][0]["fix"]["explain"]
            .as_str()
            .unwrap()
            .contains("--quality")
    );
    assert!(!world.0.join("big.html").exists());
}

struct Running {
    child: Child,
    stdout: Receiver<String>,
    stderr: Receiver<String>,
    host: String,
}

impl Running {
    fn start(world: &World, verb: &str) -> Self {
        let child = world
            .command(&[verb, "--port", "0"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut running = Self {
            child,
            stdout: mpsc::channel().1,
            stderr: mpsc::channel().1,
            host: String::new(),
        };
        running.stdout = lines(running.child.stdout.take().unwrap());
        running.stderr = lines(running.child.stderr.take().unwrap());
        let report = read_report(&running.stdout);
        assert_eq!(report["command"], verb);
        assert_eq!(report["ok"], true, "{report}");
        running.host = report["url"]
            .as_str()
            .unwrap()
            .strip_prefix("http://")
            .unwrap()
            .into();
        assert!(running.host.starts_with("127.0.0.1:"));
        running
    }

    fn get(&self, path: &str) -> Vec<u8> {
        let mut stream = self.stream();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {}\r\n\r\n", self.host).unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        assert!(response.starts_with(b"HTTP/1.1 200"));
        let end = response
            .windows(4)
            .position(|part| part == b"\r\n\r\n")
            .unwrap();
        response.split_off(end + 4)
    }

    fn stream(&self) -> TcpStream {
        let stream = TcpStream::connect(&self.host).unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        stream.set_write_timeout(Some(TIMEOUT)).unwrap();
        stream
    }

    fn socket(&self) -> WebSocket<TcpStream> {
        let (socket, response) =
            tungstenite::client(format!("ws://{}/ws?sync=1", self.host), self.stream()).unwrap();
        assert_eq!(response.status(), 101);
        socket
    }

    fn finish(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        assert_eq!(
            self.stdout.recv_timeout(TIMEOUT),
            Err(mpsc::RecvTimeoutError::Disconnected),
            "server wrote more than one stdout document"
        );
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn lines(pipe: impl Read + Send + 'static) -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(pipe).lines() {
            if sender.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    receiver
}

fn read_report(lines: &Receiver<String>) -> Value {
    let line = lines.recv_timeout(TIMEOUT).unwrap();
    let report: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"));
    assert_eq!(report["schema_version"], 1);
    report
}

#[test]
fn view_serves_viewer_and_scene_with_textures() {
    let world = World::new(
        "view",
        &format!("{SMALL}\n[[material]]\nid='marble'\nbase_color_texture='sample.png'\n"),
    );
    let assets = world.0.join(".vastu/library");
    fs::create_dir_all(&assets).unwrap();
    image::RgbaImage::from_pixel(1, 1, image::Rgba([10, 20, 30, 255]))
        .save(assets.join("sample.png"))
        .unwrap();

    let running = Running::start(&world, "view");
    assert!(
        String::from_utf8(running.get("/"))
            .unwrap()
            .contains("<canvas")
    );
    let scene = decode_scene(&running.get("/scene.vscn")).unwrap();
    assert_eq!(scene.scene.nodes[0].id, "a");
    assert!(scene.textures["sample.png"].starts_with(b"\x89PNG"));
    running.finish();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let failed = world.run(&["view", "--port", &port], 4);
    assert_eq!(failed["diagnostics"][0]["code"], "E-SERVE-IO");
}

fn get_patch(socket: &mut WebSocket<TcpStream>, scene: &mut ViewerScene, revision: &str, id: &str) {
    assert_eq!(socket.read().unwrap(), Message::Text(revision.into()));
    let Message::Binary(bytes) = socket.read().unwrap() else {
        panic!("expected a VSPT patch");
    };
    let changes = scene.apply_patch(&bytes).unwrap();
    assert_eq!(changes.meshes, [id.to_owned()].into());
    assert_eq!(changes.nodes, [id.to_owned()].into());
    assert!(changes.materials.is_empty());
    assert!(changes.textures.is_empty());
}

#[test]
fn watch_patches_only_changed_node_and_keeps_last_good_scene_on_error() {
    let world = World::new("watch", &format!("include=['includes.toml']\n{SMALL}"));
    world.write("includes.toml", "include=['b.toml']");
    world.write("b.toml", BOX_B);
    let running = Running::start(&world, "watch");
    let mut socket = running.socket();
    let initial = running.get("/scene.vscn");
    let mut scene = decode_scene(&initial).unwrap();

    world.write("b.toml", &BOX_B.replace("[1,1,1]", "[11,1,1]"));
    get_patch(&mut socket, &mut scene, "1", "b");
    assert_eq!(scene.scene.meshes["b"].bounds().size(), [11., 1., 1.]);
    let report = read_report(&running.stderr);
    assert_eq!(report["command"], "watch");
    assert_eq!(report["ok"], true);
    assert_eq!(report["changed_nodes"], json!(["b"]));
    assert_eq!(report["totals"]["built"], 1);
    let last_good = running.get("/scene.vscn");
    assert_eq!(decode_scene(&last_good).unwrap(), scene);

    world.write(
        "b.toml",
        "[[structure]]\nid='b'\nkind='kiosk'\ncolumns=2\nradius=2\ndome='onion'\n",
    );
    let Message::Text(error) = socket.read().unwrap() else {
        panic!("expected a diagnostic overlay");
    };
    assert!(error.starts_with("diagnostics:"));
    let report = read_report(&running.stderr);
    assert_eq!(report["ok"], false);
    assert_eq!(report["stage"], "build");
    let diagnostic = &report["diagnostics"][0];
    assert!(error.contains(diagnostic["code"].as_str().unwrap()));
    assert!(error.contains("b.toml"));
    assert!(error.contains(diagnostic["fix"]["explain"].as_str().unwrap()));
    assert_eq!(running.get("/scene.vscn"), last_good);
    let mut new_client = running.socket();
    assert_eq!(new_client.read().unwrap(), Message::Text(error));
    new_client.close(None).unwrap();
    assert!(matches!(new_client.read().unwrap(), Message::Close(_)));

    world.write("b.toml", BOX_B);
    get_patch(&mut socket, &mut scene, "2", "b");
    assert_eq!(socket.read().unwrap(), Message::Text("diagnostics:".into()));
    let report = read_report(&running.stderr);
    assert_eq!(report["changed_nodes"], json!(["b"]));
    assert_eq!(report["totals"]["built"], 0);
    assert_eq!(decode_scene(&running.get("/scene.vscn")).unwrap(), scene);

    world.write("includes.toml", "include=['new.toml']");
    let error = socket.read().unwrap().into_text().unwrap();
    assert!(error.starts_with("diagnostics:") && error.contains("new.toml"));
    assert_eq!(read_report(&running.stderr)["ok"], false);
    world.write("new.toml", &BOX_B.replace("[1,1,1]", "[5,1,1]"));
    get_patch(&mut socket, &mut scene, "3", "b");
    assert_eq!(socket.read().unwrap(), Message::Text("diagnostics:".into()));
    assert_eq!(read_report(&running.stderr)["ok"], true);

    world.write("includes.toml", "# Remove b");
    get_patch(&mut socket, &mut scene, "4", "b");
    assert_eq!(read_report(&running.stderr)["changed_nodes"], json!(["b"]));
    assert!(!scene.scene.meshes.contains_key("b"));

    let updated = SMALL.replace("[2,2,2]", "[4,2,2]");
    world.write("build.toml", &updated);
    get_patch(&mut socket, &mut scene, "5", "a");
    assert_eq!(read_report(&running.stderr)["changed_nodes"], json!(["a"]));
    assert_eq!(scene.scene.meshes["a"].bounds().size(), [4., 2., 2.]);

    world.write("build.toml", &updated.replace("'viewer'", "'renamed'"));
    assert_eq!(socket.read().unwrap(), Message::Text("reload".into()));
    assert_eq!(read_report(&running.stderr)["ok"], true);
    assert_eq!(
        decode_scene(&running.get("/scene.vscn"))
            .unwrap()
            .scene
            .name,
        "renamed"
    );
    socket.close(None).unwrap();
    running.finish();
}
