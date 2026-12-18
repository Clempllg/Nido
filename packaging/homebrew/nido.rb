# Copy of the cask published in the tap repository (homebrew-nido, Casks/nido.rb).
# The tap is the source of truth; this file is kept for reference and release automation.
# Install: brew install --cask Clempllg/nido/nido
cask "nido" do
  version "1.0.0"
  sha256 "TODO_REPLACE_WITH_SHA256_OF_THE_DMG" # updated by scripts/update-cask.sh on each release

  url "https://github.com/Clempllg/Nido/releases/download/v#{version}/Nido_#{version}_aarch64.dmg",
      verified: "github.com/Clempllg/Nido/"
  name "Nido"
  desc "Discover, download and chat with local LLMs, rated for your hardware"
  homepage "https://github.com/Clempllg/Nido"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64
  depends_on macos: :ventura

  app "Nido.app"

  # Nido is not signed or notarized yet: clear the quarantine flag so macOS opens it.
  # Remove this block once releases are notarized.
  postflight_steps do
    run "/usr/bin/xattr",
        args: ["-dr", "com.apple.quarantine", "{{appdir}}/Nido.app"]
  end

  zap trash: [
    "~/Library/Application Support/io.github.clempellegry.nido",
    "~/Library/Logs/io.github.clempellegry.nido",
  ]
end
