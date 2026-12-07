cask "patchbay" do
  version "1.1.0"
  sha256 "a5b67f7451764d8669f370e18e1ba1caa5984c6a66c706363e56ce3299d2eeaa"

  url "https://github.com/x-ryoppippi/patchbay/releases/download/v#{version}/Patchbay-macos-arm64.zip"
  name "Patchbay"
  desc "Menu bar router for audio devices and display controls"
  homepage "https://github.com/x-ryoppippi/patchbay"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  conflicts_with cask: "patchbay@nightly"
  depends_on arch: :arm64
  depends_on macos: ">= :tahoe"

  app "Patchbay.app"

  zap trash: [
    "~/Library/Application Support/Audio Switcher",
    "~/Library/Application Support/Patchbay",
  ]
end
