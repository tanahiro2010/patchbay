cask "device-switcher" do
  version "0.1.0"
  sha256 :no_check

  url "https://github.com/x-ryoppippi/device-switcher.git",
      using: :git,
      tag: "brew-v#{version}",
      revision: "83186e0a8634e4023238a5b22a3f3f66c075baef"
  name "Device Switcher"
  desc "Menu bar app for switching audio devices"
  homepage "https://github.com/x-ryoppippi/device-switcher"

  depends_on arch: :arm64, macos: :tahoe
  app "Device Switcher.app"
end
