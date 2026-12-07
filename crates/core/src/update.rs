#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    Idle,
    Checking,
    Downloading,
    Current,
    Failed(String),
    Ready(String),
    Download { url: String },
}

impl Status {
    pub fn text(&self, auto_update: bool, download_only: bool) -> String {
        match self {
            Status::Off => "Off".into(),
            Status::Checking => "Checking…".into(),
            Status::Downloading => "Downloading…".into(),
            Status::Failed(e) => {
                format!("Couldn't update: {}", e.lines().next().unwrap_or_default())
            }
            Status::Ready(version) => format!("Ready: {version}"),
            Status::Download { .. } => "Download only".into(),
            Status::Idle | Status::Current if download_only => "Download only".into(),
            Status::Idle if !auto_update => "Off".into(),
            Status::Idle => "Not checked yet".into(),
            Status::Current => "Up to date".into(),
        }
    }

    pub fn can_check(&self) -> bool {
        matches!(
            self,
            Status::Idle | Status::Current | Status::Failed(_) | Status::Download { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Updates {
    pub status: Status,
    pub download_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateEffect {
    SetEnabled(bool),
    Check,
    OpenDownload,
    Install,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateNotice {
    Changed,
    Ready,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_where_the_updater_is() {
        let text = |status: Status| status.text(true, false);
        assert_eq!(text(Status::Off), "Off");
        assert_eq!(text(Status::Idle), "Not checked yet");
        assert_eq!(text(Status::Checking), "Checking…");
        assert_eq!(text(Status::Downloading), "Downloading…");
        assert_eq!(text(Status::Current), "Up to date");
        assert_eq!(text(Status::Ready("0.3.0".into())), "Ready: 0.3.0");
        assert_eq!(
            text(Status::Failed("/usr/bin/curl failed: timed out\nmore".into())),
            "Couldn't update: /usr/bin/curl failed: timed out"
        );
        assert_eq!(Status::Idle.text(false, false), "Off");
        assert_eq!(Status::Current.text(false, false), "Up to date");
        assert_eq!(Status::Current.text(true, true), "Download only");
        assert_eq!(
            text(Status::Download {
                url: "https://example.com/Patchbay-macos-arm64.zip".into()
            }),
            "Download only"
        );
    }

    #[test]
    fn checks_only_when_nothing_is_under_way() {
        assert!(Status::Current.can_check());
        assert!(Status::Failed("x".into()).can_check());
        assert!(!Status::Off.can_check());
        assert!(!Status::Checking.can_check());
        assert!(!Status::Downloading.can_check());
        assert!(!Status::Ready("0.3.0".into()).can_check());
    }
}
