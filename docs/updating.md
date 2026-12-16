# Getting updates

Every version is published on the **Releases** page:
https://github.com/SajmustafaKe/showcore/releases

Each release has the app to download and plain notes on what is new, fixed or changed. The same notes are in [CHANGELOG.md](../CHANGELOG.md).

## Be told about new versions

showcore tells you itself: when it starts, it checks GitHub, and if a newer release is out the bottom bar shows **Update available** (click it to open the download page). Settings > **Updates** has a **Check for updates** button and a switch to turn the start-up check off.

To be told by email as well:


On the repository page choose **Watch > Custom > Releases**. GitHub then emails you when a version is published. The Releases page also has an Atom feed: https://github.com/SajmustafaKe/showcore/releases.atom

## Install an update

1. Download from the newest release: `showcore-<version>-macos-arm64.dmg` (Apple Silicon), `showcore-<version>-macos-x64.dmg` (Intel Mac) or `showcore-<version>-windows-x64-setup.exe` (Windows, new and untested).
2. Quit showcore. On a Mac, open the disk image and drag **showcore** onto **Applications**, replacing the old one. On Windows, run the installer; it replaces the old version.
3. First launch: if macOS blocks it, run `xattr -dr com.apple.quarantine /Applications/showcore.app` or right-click the app and choose **Open**. If it asks to use the Keychain, choose **Always Allow**.

Your songs, services, themes and settings are kept. They are not inside the app.

The app tells you about updates but does not install them. Installing by itself needs a signing certificate, which is not set up.

## Which version do I have?

Settings > Updates shows it after you press **Check for updates**. In Terminal: `defaults read /Applications/showcore.app/Contents/Info CFBundleShortVersionString`.

## For maintainers: making a release

1. Bump `version` in `Cargo.toml` (workspace) and `src-tauri/tauri.conf.json`.
2. Add a section to `CHANGELOG.md`.
3. Build: `export CXXFLAGS="-D_LIBCPP_DISABLE_AVAILABILITY"; npx tauri build`.
4. Pack: `hdiutil create -volname showcore -srcfolder target/release/bundle/macos/showcore.app -ov -format UDZO showcore-<version>-macos-x64.dmg`.
5. Tag and publish: `git tag v<version> && git push --tags && gh release create v<version> showcore-<version>-macos-x64.dmg --notes-file <notes>`.

Steps 3 to 5 are done for you: pushing a `v*` tag runs `.github/workflows/release.yml`, which builds the Intel Mac, Apple Silicon and Windows apps (about 12 minutes) and attaches them to the release. Then edit the release notes.
