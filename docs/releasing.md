# Releasing Nido

## Test build

1. In GitHub Actions, open **Release**, choose **Run workflow**, and select the ref to test. Record the run URL and commit SHA.
2. Download and extract the **Nido-arm64** artifact from the successful run. It expires after seven days. The manual run uploads the DMG and checksum file without creating a release.
3. In the extracted directory, run `shasum -a 256 -c SHA256SUMS.txt`. Share the artifact run and commit with testers through the agreed testing channel.

## Apple Silicon smoke tests

Use a fresh download and a clean macOS account for first-launch checks so an existing Gatekeeper exception cannot mask the result. Verify the checksum before opening the DMG. Drag Nido to Applications and record the actual macOS version and Gatekeeper dialog for each check.

| Environment | Check |
| --- | --- |
| macOS 13 Ventura and 14 Sonoma | First launch shows the expected warning for an unsigned app. Test the Finder Control-click **Open** path in the [installation instructions](../README.md#opening-an-unsigned-app-gatekeeper). Confirm the app opens normally on the next launch. |
| macOS 15 Sequoia and later | First launch shows the expected warning. Test **System Settings → Privacy & Security → Open Anyway** and confirm the next launch works. [Apple’s Gatekeeper guide](https://support.apple.com/en-us/102445) |
| Fresh install | Confirm hardware detection and Marketplace ratings. Download a small public GGUF, pause and resume, and confirm it appears under Installed. Open it in Chat and confirm the bundled runtime streams a reply. Quit and reopen to check chat history and the installed model. |
| Upgrade | With a backed-up test database, replace Nido with the candidate. Confirm existing chats, settings, and installed models survive and a new reply can stream. |

## Tester feedback

Reply in the testing thread with the run or tag, commit, Mac chip and RAM, macOS version, and pass, fail, or skipped for each applicable check. For a failure, add steps to reproduce, expected and actual behavior, and the model and quantization when relevant. File reproducible bugs with the [bug report template](../.github/ISSUE_TEMPLATE/bug_report.yml). Include screenshots or relevant excerpts from **Settings → About → Open Logs Folder** after removing tokens, personal paths, and chat contents.

## Tag and publish

1. Verify that CI passes on the release commit and that `package.json`, `src-tauri/tauri.conf.json`, the Cargo workspace version, and the changelog agree. Create an annotated tag such as `git tag -a v1.0.0 -m "Release v1.0.0"` on that commit and push it with `git push origin v1.0.0`.
2. After the tag-triggered [Release workflow](../.github/workflows/release.yml) completes, review the draft release notes and confirm the tag points to the tested commit.
3. Download the draft DMG and `SHA256SUMS.txt`. Run `shasum -a 256 -c SHA256SUMS.txt`, then smoke-test the draft DMG itself. Publish the draft after review.

## Homebrew tap

The cask lives in its own repository, [Clempllg/homebrew-nido](https://github.com/Clempllg/homebrew-nido), which is the only source of truth for it. This repository does not carry a copy.

After publishing a release, update the cask in the tap:

1. In a clone of the tap, run `./scripts/update-cask.sh <version>`. It downloads the release DMG, computes its SHA-256 and rewrites `version` and `sha256` in `Casks/nido.rb`.
2. Open a pull request on the tap with the change.
3. Check it with `brew audit --cask --strict nido` and `brew install --cask ./Casks/nido.rb`.

## Updates and rollback

Updates use the new release DMG. Quit Nido before replacing the app or touching its data. Before launching the new version, copy `nido.db` and any accompanying `nido.db-wal` and `nido.db-shm` files together to a dated backup. The default directory is `~/Library/Application Support/io.github.clempellegry.nido/`. For a test run with `NIDO_DATA_DIR` set, use that directory.

If rollback is needed, quit Nido, move the current database and its sidecar files into a separate backup, restore the matching pre-upgrade set, and reinstall the previous verified DMG. Confirm chats and settings after launch. Restoring the previous database reverts chats, settings, and model records changed since that backup. Keep model files in their configured directory.

If a published build causes upgrade or launch failures, record the affected version in its release notes, direct users to the previous verified release when available, and publish the fix under a new version and tag.
