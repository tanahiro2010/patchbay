use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use patchbay_core::update::{Status, UpdateNotice, Updates};
use serde::Deserialize;

mod bundle;

use bundle::{Installed, Method, Staged, remove_beside};

const FIRST_CHECK: Duration = Duration::from_secs(60);
const INTERVAL: Duration = Duration::from_hours(6);
const SLEEP_RECHECK: Duration = Duration::from_secs(60);

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct Feed {
    pub version: String,
    pub build: u64,
    pub url: String,
    pub sha256: String,
}

impl Feed {
    fn parse(json: &str) -> Result<Feed, String> {
        serde_json::from_str(json).map_err(|e| format!("the update feed is invalid: {e}"))
    }
}

fn is_web_page(unsigned_url: &str) -> bool {
    unsigned_url.starts_with("https://")
}

fn off_by_env() -> bool {
    std::env::var_os("PATCHBAY_DISABLE_UPDATES").is_some_and(|v| v == "1")
}

fn wait_slice(deadline: SystemTime, now: SystemTime) -> Duration {
    deadline
        .duration_since(now)
        .unwrap_or_default()
        .min(SLEEP_RECHECK)
}

enum Found {
    Staged(Staged),
    Download { version: String, url: String },
}

#[derive(Debug)]
enum Staging {
    Empty,
    Ready(Staged),
    TakenForSwap,
}

pub type Notify = Box<dyn Fn(UpdateNotice) + Send + Sync>;

#[derive(Clone)]
pub struct Updater {
    shared: Arc<Shared>,
}

struct Shared {
    enabled: AtomicBool,
    available: bool,
    download_only: bool,
    inner: Mutex<Inner>,
    wake: Mutex<bool>,
    signal: Condvar,
    notify: Notify,
}

struct Inner {
    status: Status,
    staging: Staging,
}

impl Updater {
    pub fn start(enabled: bool, notify: Notify) -> Updater {
        let installed = if off_by_env() {
            Ok(None)
        } else {
            Installed::current().inspect_err(|e| eprintln!("updates are off: {e}"))
        };
        let installed = installed.ok().flatten();
        let download_only = installed
            .as_ref()
            .is_some_and(|i| i.method == Method::DownloadOnly);
        let updater = Updater {
            shared: Arc::new(Shared {
                enabled: AtomicBool::new(enabled),
                available: bundle::info_string(bundle::FEED_KEY).is_some(),
                download_only,
                inner: Mutex::new(Inner {
                    status: if installed.is_some() {
                        Status::Idle
                    } else {
                        Status::Off
                    },
                    staging: Staging::Empty,
                }),
                wake: Mutex::new(false),
                signal: Condvar::new(),
                notify,
            }),
        };
        let Some(installed) = installed else {
            return updater;
        };
        match installed.method {
            Method::Install => remove_beside(&installed.bundle),
            Method::DownloadOnly => eprintln!(
                "updates are download only: {} can't be replaced in place",
                installed.bundle.display()
            ),
        }
        let shared = updater.shared.clone();
        std::thread::Builder::new()
            .name("patchbay-update".into())
            .spawn(move || run(&shared, &installed))
            .expect("spawn updater");
        updater
    }

    pub fn updates(&self) -> Option<Updates> {
        self.shared.available.then(|| Updates {
            status: self.status(),
            download_only: self.shared.download_only,
        })
    }

    pub fn status(&self) -> Status {
        self.shared.lock().status.clone()
    }

    pub fn set_enabled(&self, enabled: bool) {
        let was = self.shared.enabled.swap(enabled, Ordering::Relaxed);
        if enabled && !was {
            self.check_now();
        }
    }

    pub fn check_now(&self) {
        if !self.status().can_check() {
            return;
        }
        *self.shared.wake.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.shared.signal.notify_all();
    }

    pub fn open_download(&self) {
        let Status::Download { url } = self.status() else {
            return;
        };
        if !is_web_page(&url) {
            return eprintln!("not opening the update download {url}");
        }
        if let Err(e) = Command::new("/usr/bin/open").arg(&url).spawn() {
            eprintln!("couldn't open {url}: {e}");
        }
    }

    pub fn install_staged(&self) -> Result<bool, String> {
        let Some(staged) = self.take_staged() else {
            return Ok(false);
        };
        let version = staged.version.clone();
        match staged.swap() {
            Ok(()) => Ok(true),
            Err(e) => {
                let e = format!("couldn't install Patchbay {version}: {e}");
                self.shared.lock().staging = Staging::Empty;
                self.shared.set_status(Status::Failed(e.clone()));
                Err(e)
            }
        }
    }

    pub fn install_on_quit(&self) {
        let Some(staged) = self.take_staged() else {
            return;
        };
        let version = staged.version.clone();
        if let Err(e) = staged.swap() {
            eprintln!("couldn't install Patchbay {version} at quit: {e}");
        }
    }

    fn take_staged(&self) -> Option<Staged> {
        let mut inner = self.shared.lock();
        match std::mem::replace(&mut inner.staging, Staging::TakenForSwap) {
            Staging::Ready(staged) => Some(staged),
            other => {
                inner.staging = other;
                None
            }
        }
    }
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_status(&self, status: Status) {
        self.lock().status = status;
        (self.notify)(UpdateNotice::Changed);
    }

    fn wait(&self, delay: Duration) -> bool {
        let deadline = SystemTime::now() + delay;
        let mut asked = self.wake.lock().unwrap_or_else(|e| e.into_inner());
        while !*asked {
            let wait = wait_slice(deadline, SystemTime::now());
            if wait.is_zero() {
                break;
            }
            asked = self
                .signal
                .wait_timeout(asked, wait)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        std::mem::take(&mut *asked)
    }
}

fn run(shared: &Shared, installed: &Installed) {
    let mut asked = shared.wait(FIRST_CHECK);
    let mut announced = None;
    loop {
        let idle = match shared.lock().staging {
            Staging::TakenForSwap => return,
            Staging::Ready(_) => false,
            Staging::Empty => true,
        };
        if idle && (asked || shared.enabled.load(Ordering::Relaxed)) {
            shared.set_status(Status::Checking);
            match check(shared, installed) {
                Ok(Some(Found::Staged(staged))) => adopt(shared, staged),
                Ok(Some(Found::Download { version, url })) => {
                    if announced.as_ref() != Some(&version) {
                        eprintln!("Patchbay {version} is available: {url}");
                        announced = Some(version);
                    }
                    shared.set_status(Status::Download { url });
                }
                Ok(None) => shared.set_status(Status::Current),
                Err(e) => {
                    eprintln!("couldn't update: {e}");
                    shared.set_status(Status::Failed(e));
                }
            }
        }
        asked = shared.wait(INTERVAL);
    }
}

fn adopt(shared: &Shared, staged: Staged) {
    let mut inner = shared.lock();
    if matches!(inner.staging, Staging::TakenForSwap) {
        drop(inner);
        staged.discard();
        return;
    }
    eprintln!("Patchbay {} is ready to install", staged.version);
    inner.status = Status::Ready(staged.version.clone());
    inner.staging = Staging::Ready(staged);
    drop(inner);
    (shared.notify)(UpdateNotice::Ready);
}

fn check(shared: &Shared, installed: &Installed) -> Result<Option<Found>, String> {
    let feed = installed.fetch_feed()?;
    if feed.build <= installed.build {
        return Ok(None);
    }
    Ok(Some(match installed.method {
        Method::Install => {
            shared.set_status(Status::Downloading);
            Found::Staged(installed.stage(&feed)?)
        }
        Method::DownloadOnly => Found::Download {
            version: feed.version,
            url: feed.url,
        },
    }))
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use super::bundle::tests::{bundle, marker, temporary};
    use super::*;

    #[test]
    fn reads_the_feed() {
        let feed = Feed::parse(
            r#"{"version":"1.2.0","build":42,"url":"https://example.com/Patchbay-macos-arm64.zip","sha256":"ab"}"#,
        )
        .unwrap();
        assert_eq!(
            feed,
            Feed {
                version: "1.2.0".into(),
                build: 42,
                url: "https://example.com/Patchbay-macos-arm64.zip".into(),
                sha256: "ab".into(),
            }
        );
    }

    #[test]
    fn rejects_a_feed_without_a_checksum() {
        assert!(Feed::parse(r#"{"version":"1.2.0","build":42,"url":"u"}"#).is_err());
    }

    #[test]
    fn waits_are_bounded_and_wall_clock_jumps_can_pass_the_deadline() {
        let start = SystemTime::UNIX_EPOCH;
        let deadline = start + Duration::from_hours(12);
        assert_eq!(wait_slice(deadline, start), Duration::from_secs(60));
        assert_eq!(
            wait_slice(deadline, deadline - Duration::from_secs(1)),
            Duration::from_secs(1)
        );
        assert_eq!(
            wait_slice(deadline, start + Duration::from_hours(13)),
            Duration::ZERO
        );
    }

    fn staged_updater(staged: Staged) -> Updater {
        Updater {
            shared: Arc::new(Shared {
                enabled: AtomicBool::new(false),
                available: false,
                download_only: false,
                inner: Mutex::new(Inner {
                    status: Status::Ready(staged.version.clone()),
                    staging: Staging::Ready(staged),
                }),
                wake: Mutex::new(false),
                signal: Condvar::new(),
                notify: Box::new(|_| {}),
            }),
        }
    }

    #[test]
    fn installing_a_staged_update_only_swaps_once_and_returns_to_the_caller() {
        let root = temporary("install-staged");
        let installed = root.join("Patchbay.app");
        let update = root.join("update/Patchbay.app");
        bundle(&installed, "old");
        bundle(&update, "new");
        let updater = staged_updater(Staged {
            update: update.clone(),
            installed: installed.clone(),
            version: "next".into(),
        });

        assert_eq!(updater.install_staged(), Ok(true));
        assert_matches!(updater.shared.lock().staging, Staging::TakenForSwap);
        assert_eq!(marker(&installed), "new");
        assert_eq!(marker(&update), "old");
        assert_eq!(updater.install_staged(), Ok(false));
        assert_eq!(marker(&installed), "new");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_failed_install_reports_failure_without_applying_or_relaunching() {
        let root = temporary("install-failed");
        let installed = root.join("Patchbay.app");
        bundle(&installed, "old");
        let staging = root.join(".Patchbay-update-failed");
        std::fs::create_dir_all(&staging).unwrap();
        let updater = staged_updater(Staged {
            update: staging.join("missing.app"),
            installed: installed.clone(),
            version: "next".into(),
        });

        assert!(updater.install_staged().is_err());
        assert_matches!(updater.shared.lock().staging, Staging::Empty);
        assert_matches!(updater.status(), Status::Failed(_));
        assert_eq!(marker(&installed), "old");
        assert!(!staging.exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
