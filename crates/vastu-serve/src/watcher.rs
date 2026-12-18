use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use crate::Error;

const POLL: Duration = Duration::from_millis(200);
const DEBOUNCE: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    modified: SystemTime,
    len: u64,
}

/// Polls explicit paths and calls a rebuild callback once they settle.
///
/// Missing files are valid watch targets. A creation or removal is a change.
pub struct Watcher {
    stop: Sender<()>,
    worker: Option<JoinHandle<()>>,
}

impl Watcher {
    /// Start polling the paths every 200 ms with a trailing 50 ms debounce.
    ///
    /// Callback results contain sorted, deduplicated changed paths or an error
    /// inspecting a path. The callback runs on the watch thread.
    pub fn new(
        paths: impl IntoIterator<Item = PathBuf>,
        mut rebuild: impl FnMut(Result<Vec<PathBuf>, Error>) + Send + 'static,
    ) -> Result<Self, Error> {
        let mut stamps = BTreeMap::new();
        for path in paths {
            let observed = stamp(&path)?;
            stamps.insert(path, observed);
        }
        if stamps.is_empty() {
            return Err(Error::NoPaths);
        }
        let (stop, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("vastu-watch".into())
            .spawn(move || {
                let mut pending = BTreeSet::new();
                let mut failures = BTreeSet::new();
                let mut deadline: Option<Instant> = None;
                loop {
                    let wait = deadline
                        .map_or(POLL, |time| time.saturating_duration_since(Instant::now()));
                    if receiver.recv_timeout(wait) != Err(mpsc::RecvTimeoutError::Timeout) {
                        break;
                    }
                    for (path, previous) in &mut stamps {
                        match stamp(path) {
                            Ok(observed) => {
                                failures.remove(path);
                                if *previous != observed {
                                    *previous = observed;
                                    pending.insert(path.clone());
                                    deadline = Some(Instant::now() + DEBOUNCE);
                                }
                            }
                            Err(error) if failures.insert(path.clone()) => rebuild(Err(error)),
                            Err(_) => {}
                        }
                    }
                    if deadline.is_some_and(|time| time <= Instant::now()) {
                        deadline = None;
                        rebuild(Ok(std::mem::take(&mut pending).into_iter().collect()));
                    }
                }
            })
            .map_err(|e| Error::Io("watcher thread", e))?;
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }

    /// Stop polling and wait for an active rebuild callback to finish.
    pub fn shutdown(mut self) -> Result<(), Error> {
        self.join()
    }

    fn join(&mut self) -> Result<(), Error> {
        if let Some(worker) = self.worker.take() {
            let _ = self.stop.send(());
            worker.join().map_err(|_| Error::Worker("watcher"))?;
        }
        Ok(())
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        if let Err(error) = self.join() {
            eprintln!("{error}");
        }
    }
}

fn stamp(path: &PathBuf) -> Result<Option<Stamp>, Error> {
    match fs::metadata(path) {
        Ok(info) => Ok(Some(Stamp {
            modified: info.modified().map_err(|e| Error::Watch(path.clone(), e))?,
            len: info.len(),
        })),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::Watch(path.clone(), error)),
    }
}
