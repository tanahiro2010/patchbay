#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Disabled,
    Unavailable,
    WaitingForPlaybackPause,
    WaitingForMicrophonePause,
    Armed,
    Stabilizing,
    Active,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Disabled",
            Self::Unavailable => "Connected output does not offer Stereo HFP",
            Self::WaitingForPlaybackPause => "Waiting for playback pause",
            Self::WaitingForMicrophonePause => "Waiting for microphone to pause",
            Self::Armed => "Waiting for AirPods microphone",
            Self::Stabilizing => "Stabilising AirPods audio",
            Self::Active => "48 kHz Stereo HFP",
        }
    }
}
