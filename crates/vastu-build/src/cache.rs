//! Cache format: version, input key, payload digest, then a length-limited
//! little-endian bincode record. Check integrity before allocating collections.
use crate::{OpeningVolume, diagnostics as diag, environment::Materials};
use bincode::Options;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};
use vastu_core::{Diagnostic, content_hash};
use vastu_mesh::{Camera, Look, Mesh, Transform};

const MAGIC: &[u8] = b"VASTU\0\x01";
const HASH_LEN: usize = 64;

#[derive(Serialize, Deserialize)]
pub(crate) enum Chunk {
    Materials(Materials),
    Look(Look),
    Camera(Camera),
    Terrain {
        land: Mesh,
        water: Option<Mesh>,
    },
    Solid {
        parts: Vec<(String, Mesh)>,
        misses: Vec<String>,
        pending: bool,
        modifiers: bool,
        cuts: Vec<String>,
        voids: Vec<OpeningVolume>,
    },
    Species(Mesh),
    Scatter {
        key: String,
        instances: Vec<Transform>,
    },
    Building(BTreeMap<String, Mesh>),
}

fn codec() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .reject_trailing_bytes()
}

fn decode(bytes: &[u8], key: &str) -> Option<Chunk> {
    let record = bytes.strip_prefix(MAGIC)?.strip_prefix(key.as_bytes())?;
    let (checksum, data) = record.split_at_checked(HASH_LEN)?;
    if checksum != content_hash(data).as_bytes() {
        return None;
    }
    codec().with_limit(data.len() as u64).deserialize(data).ok()
}

fn save(path: &Path, key: &str, data: &Chunk) -> io::Result<()> {
    let mut bytes = Vec::from(MAGIC);
    bytes.extend(key.as_bytes());
    let at = bytes.len();
    bytes.resize(at + HASH_LEN, 0);
    codec()
        .serialize_into(&mut bytes, data)
        .map_err(io::Error::other)?;
    let hash = content_hash(&bytes[at + HASH_LEN..]);
    bytes[at..at + HASH_LEN].copy_from_slice(hash.as_bytes());
    write_atomic(path, &bytes)
}

// Replace the destination only after its complete contents are available.
// The process ID and counter affect temporary filenames only.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let (temp, mut file) = loop {
        let sequence = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_extension(format!("{}.{}.tmp", std::process::id(), sequence));
        match fs::File::create_new(&temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = file.write_all(bytes);
    drop(file);
    result
        .and_then(|_| fs::rename(&temp, path))
        .inspect_err(|_| {
            let _ = fs::remove_file(temp);
        })
}

pub(crate) struct Outcome {
    pub chunk: Option<Chunk>,
    pub cached: bool,
    pub diagnostics: Vec<Diagnostic>,
    pub millis: f64,
}

pub(crate) fn run(
    dir: &Path,
    id: &str,
    key: &str,
    compute: impl FnOnce(&mut Vec<Diagnostic>) -> Result<Chunk, Diagnostic>,
) -> Outcome {
    let start = std::time::Instant::now();
    let mut diagnostics = Vec::new();
    let path = dir.join(format!("{key}.bin"));
    let warn = |message| diag::CACHE.diagnostic(&path.to_string_lossy(), "", Some(id), message);
    let hit = match fs::read(&path) {
        Ok(bytes) => {
            let chunk = decode(&bytes, key);
            if chunk.is_none() {
                diagnostics.push(warn(
                    "invalid cache header, digest or payload, rebuilding".into(),
                ));
            }
            chunk
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => {
            diagnostics.push(warn(e.to_string()));
            None
        }
    };
    let cached = hit.is_some();
    let chunk = hit.or_else(|| {
        let before = diagnostics.len();
        match compute(&mut diagnostics) {
            Ok(data) => {
                // Custom backends can return arbitrary, non-serializable
                // diagnostics. Recompute those results to preserve findings.
                if diagnostics.len() == before
                    && let Err(e) = save(&path, key, &data)
                {
                    diagnostics.push(warn(format!("cannot save cache entry: {e}")));
                }
                Some(data)
            }
            Err(d) => {
                diagnostics.push(d);
                None
            }
        }
    });
    Outcome {
        chunk,
        cached,
        diagnostics,
        millis: start.elapsed().as_secs_f64() * 1000.,
    }
}
