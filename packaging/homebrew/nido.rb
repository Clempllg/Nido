# Homebrew cask template for Nido. Not published anywhere yet.
#
# To use it, create a tap (for example `homebrew-nido`), copy this file to `Casks/nido.rb`,
# and fill in the two TODO values from the GitHub Release:
#   - sha256: the value for the .dmg in SHA256SUMS.txt
#   - the repository owner in `url` / `homepage` if it changes
cask "nido" do
  version "1.0.0"
  sha256 "TODO_REPLACE_WITH_SHA256_OF_THE_DMG" # TODO: placeholder, must be replaced per release

  url "https://github.com/Clempllg/Nido/releases/download/v#{version}/Nido_#{version}_aarch64.dmg"
  name "Nido"
  desc "Discover, download and chat with local LLMs, rated for your Mac"
  homepage "https://github.com/Clempllg/Nido"

  depends_on arch: :arm64
  depends_on macos: ">= :ventura"

  app "Nido.app"

  # The app is unsigned and not notarized; clear the quarantine flag so it opens.
  postflight do
    system_command "/usr/bin/xattr",
                   args: ["-dr", "com.apple.quarantine", "#{appdir}/Nido.app"]
  end

  zap trash: [
    "~/Library/Application Support/io.github.clempellegry.nido",
    "~/Library/Logs/io.github.clempellegry.nido",
  ]
end
