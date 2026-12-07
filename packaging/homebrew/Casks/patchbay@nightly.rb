cask "patchbay@nightly" do
  version :latest
  sha256 :no_check

  url "https://github.com/x-ryoppippi/patchbay/releases/download/nightly/Patchbay-macos-arm64.zip"
  name "Patchbay Nightly"
  desc "Menu bar router for audio devices and display controls"
  homepage "https://github.com/x-ryoppippi/patchbay"

  auto_updates true
  conflicts_with cask: "patchbay"
  depends_on arch: :arm64
  depends_on macos: :tahoe

  app "Patchbay.app"

  preflight do
    system_command "/usr/bin/codesign",
                   args: [
                     "--verify",
                     "--deep",
                     "--strict",
                     "-R=anchor apple generic and certificate leaf[subject.OU] = \"M86FM2T8EX\"",
                     "#{staged_path}/Patchbay.app",
                   ]
  end

  zap trash: [
    "~/Library/Application Support/Audio Switcher",
    "~/Library/Application Support/Patchbay",
  ]
end
