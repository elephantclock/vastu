use std::fmt::Write;
use std::path::Path;

use base64::{Engine, engine::general_purpose::STANDARD};
use vastu_mesh::Scene;

use crate::{Error, encode_with_textures, scene::read_textures};

const GLUE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/viewer.js"));
const WASM_GZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/viewer_bg.wasm.gz"));
const CSS: &str = include_str!("../web/style.css");
const BODY: &str = r#"<canvas id="viewport" tabindex="0" aria-label="World viewer"></canvas>
<section id="hud" aria-label="Viewer controls"></section>
<button type="button" id="joystick" aria-label="Move">✥</button>
<div id="failure" role="alert"></div>
"#;
const PLAYBACK: &str = r#"<style>
body:has(#replay) #hud, body:has(#replay) #joystick { display: none; }
#replay { position: fixed; z-index: 2; bottom: max(16px, env(safe-area-inset-bottom)); left: 50%;
  transform: translateX(-50%); width: min(560px, calc(100% - 32px)); box-sizing: border-box;
  display: flex; align-items: center; gap: 12px; padding: 12px;
  background: #171b21; border: 1px solid #5c6572; border-radius: 12px; color: #fff; }
#replay button { min-width: 72px; }
#replay input { flex: 1; min-width: 0; accent-color: #91c9ff; }
#replay output { white-space: nowrap; font-variant-numeric: tabular-nums; }
</style>
<section id="replay" aria-label="Replay controls">
<button id="replay-play" type="button" disabled>Play</button>
<input id="replay-scrub" type="range" aria-label="Playback position" min="0" value="0" step="any" disabled>
<output id="replay-time" aria-hidden="true"></output>
</section>
"#;
const HEAD: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Vastu Viewer</title>
"#;
const CHUNK: usize = 48 * 1024;

/// Embedded browser resources used by both the local server and the share generator.
pub struct WebAssets {
    /// wasm-bindgen script.
    pub js: &'static str,
    /// Gzip-compressed WebAssembly module.
    pub wasm_gzip: &'static [u8],
}

impl WebAssets {
    /// Retrieve the browser build embedded at native compile time.
    pub fn embedded() -> Result<Self, Error> {
        if GLUE.is_empty() || WASM_GZIP.is_empty() {
            return Err(Error::WebAssets("embedded browser build is missing"));
        }
        let js = std::str::from_utf8(GLUE).map_err(|_| Error::WebAssets("glue is not UTF-8"))?;
        Ok(Self {
            js,
            wasm_gzip: WASM_GZIP,
        })
    }

    /// Construct the HTML entry point for the localhost server.
    pub fn served_page() -> String {
        let loader = include_str!("../web/served-loader.js");
        format!(
            "{HEAD}<style>{CSS}</style></head><body>{BODY}<script src=\"/viewer.js\"></script>\n<script>{loader}</script></body></html>"
        )
    }
}

/// Texture resolution tier for offline packaging.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    /// At most 512 pixels per texture dimension.
    Tier1,
    /// At most 2048 pixels per texture dimension.
    #[default]
    Tier2,
    /// Preserve source resolution up to the scene format limit.
    Tier3,
}

/// Offline HTML size and texture settings.
#[derive(Clone, Copy, Debug)]
pub struct ShareOptions {
    /// Limit in decimal megabytes.
    pub max_mb: f64,
    /// Texture resolution tier.
    pub quality: Quality,
}

impl Default for ShareOptions {
    fn default() -> Self {
        Self {
            max_mb: 60.,
            quality: Quality::default(),
        }
    }
}

/// A component of the completed HTML, measured after encoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharePart {
    /// Component name.
    pub name: &'static str,
    /// Number of bytes contributed to the HTML.
    pub bytes: usize,
}

/// Offline HTML size breakdown in descending byte order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareReport {
    /// Total byte length.
    pub bytes: usize,
    /// Component sizes including markup and base64 overhead.
    pub parts: Vec<SharePart>,
}

/// Build a self-contained HTML viewer and report its size.
pub fn share_html(
    scene: &Scene,
    asset_root: impl AsRef<Path>,
    opts: &ShareOptions,
) -> Result<(String, ShareReport), Error> {
    package(scene, asset_root.as_ref(), opts, None)
}

/// Build an offline replay viewer using the standard share assets and a serialized timeline.
pub fn share_replay_html(
    scene: &Scene,
    asset_root: impl AsRef<Path>,
    opts: &ShareOptions,
    timeline: &[u8],
) -> Result<(String, ShareReport), Error> {
    if timeline.is_empty() {
        return Err(Error::Invalid("replay timeline is empty".into()));
    }
    package(scene, asset_root.as_ref(), opts, Some(timeline))
}

fn package(
    scene: &Scene,
    asset_root: &Path,
    opts: &ShareOptions,
    timeline: Option<&[u8]>,
) -> Result<(String, ShareReport), Error> {
    let limit = opts.max_mb * 1_000_000.;
    if !limit.is_finite() || limit <= 0. || limit >= usize::MAX as f64 {
        return Err(Error::Invalid(
            "share max_mb must represent a positive finite byte limit".into(),
        ));
    }
    let assets = WebAssets::embedded()?;
    let edge = match opts.quality {
        Quality::Tier1 => Some(512),
        Quality::Tier2 => Some(2048),
        Quality::Tier3 => None,
    };
    let textures = read_textures(scene, asset_root, edge)?;
    let data = encode_with_textures(scene, &textures)?;
    assemble(&assets, &data, limit as usize, timeline)
}

fn assemble(
    assets: &WebAssets,
    scene: &[u8],
    limit: usize,
    timeline: Option<&[u8]>,
) -> Result<(String, ShareReport), Error> {
    // Fail closed even if wasm-bindgen changes its generated interface. The share
    // loader needs only initSync, which accepts in-memory module bytes.
    let invalid_glue = || Error::WebAssets("unexpected wasm-bindgen initialization glue");
    let (prefix, loader) = assets
        .js
        .split_once("    async function __wbg_load(")
        .ok_or_else(invalid_glue)?;
    let (_, sync) = loader
        .split_once("    function initSync(")
        .ok_or_else(invalid_glue)?;
    let (sync, _) = sync
        .split_once("    async function __wbg_init(")
        .ok_or_else(invalid_glue)?;
    let js = format!("{prefix}    function initSync({sync}").replace("</script", "<\\/script");
    let loader = include_str!("../web/share-loader.js");
    let header = format!(
        "{HEAD}<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'unsafe-inline'; connect-src 'none'\">\n<style>{CSS}</style></head><body>{BODY}"
    );
    let glue_tail =
        "    return Object.assign({ initSync }, exports);\n})({ __proto__: null });\n</script>\n";
    let footer = format!("<script>{loader}</script></body></html>\n");
    let mut parts = vec![
        SharePart {
            name: "HTML, CSS and loader",
            bytes: header.len() + footer.len(),
        },
        SharePart {
            name: "WASM",
            bytes: data_size("wasm", assets.wasm_gzip),
        },
        SharePart {
            name: "Scene and textures",
            bytes: data_size("scene", scene),
        },
        SharePart {
            name: "JavaScript glue",
            bytes: "<script>\n".len() + js.len() + glue_tail.len(),
        },
    ];
    let replay_script = format!(
        "<script>{}</script>\n",
        include_str!("../web/replay-loader.js")
    );
    if let Some(timeline) = timeline {
        parts.push(SharePart {
            name: "Replay timeline and controls",
            bytes: PLAYBACK.len() + replay_script.len() + data_size("timeline", timeline),
        });
    }
    let bytes = parts.iter().map(|part| part.bytes).sum();
    if bytes > limit {
        return Err(Error::ShareSize { bytes, limit });
    }
    parts.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.name.cmp(b.name)));
    let mut html = String::with_capacity(bytes);
    html.push_str(&header);
    html.push_str("<script>\n");
    html.push_str(&js);
    html.push_str(glue_tail);
    append_data(&mut html, "wasm", assets.wasm_gzip);
    append_data(&mut html, "scene", scene);
    if let Some(timeline) = timeline {
        html.push_str(PLAYBACK);
        append_data(&mut html, "timeline", timeline);
        html.push_str(&replay_script);
    }
    html.push_str(&footer);
    debug_assert_eq!(bytes, html.len());
    Ok((html, ShareReport { bytes, parts }))
}

const DATA_START: &str = "<script type=\"application/octet-stream\" class=\"";
const DATA_END: &str = "</script>\n";

fn data_size(class: &str, data: &[u8]) -> usize {
    data.len().div_ceil(CHUNK) * (DATA_START.len() + class.len() + 2 + DATA_END.len())
        + data.len().div_ceil(3) * 4
}

fn append_data(html: &mut String, class: &str, bytes: &[u8]) {
    for chunk in bytes.chunks(CHUNK) {
        write!(html, "{DATA_START}{class}\">").unwrap();
        STANDARD.encode_string(chunk, html);
        html.push_str(DATA_END);
    }
}
