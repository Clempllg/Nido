# Template for a future tap. Set the checksum from the published release.
cask "nido" do
  version "1.0.0"
  sha256 "TODO_REPLACE_WITH_SHA256_OF_THE_DMG"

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

  zap trash: [
    "~/Library/Application Support/io.github.clempellegry.nido",
    "~/Library/Logs/io.github.clempellegry.nido",
  ]
end
