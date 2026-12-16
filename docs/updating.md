# Getting updates

Every version is published on the **Releases** page:
https://github.com/SajmustafaKe/showcore/releases

Each release has the app to download and plain notes on what is new, fixed or changed. The same notes are in [CHANGELOG.md](../CHANGELOG.md).

## Be told about new versions

On the repository page choose **Watch > Custom > Releases**. GitHub then emails you when a version is published. The Releases page also has an Atom feed: https://github.com/SajmustafaKe/showcore/releases.atom

## Install an update

1. Download `showcore-<version>-macos-x64.dmg` (or the `.zip`) from the newest release.
2. Quit showcore. Open the disk image and drag **showcore** onto **Applications**, replacing the old one.
3. First launch: if macOS blocks it, run `xattr -dr com.apple.quarantine /Applications/showcore.app` or right-click the app and choose **Open**. If it asks to use the Keychain, choose **Always Allow**.

Your songs, services, themes and settings are kept. They are not inside the app.

The app does not update itself yet. That needs a signing certificate, which is not set up.

## Which version do I have?

The Settings window does not show it yet. In Terminal: `defaults read /Applications/showcore.app/Contents/Info CFBundleShortVersionString`.

## For maintainers: making a release

1. Bump `version` in `Cargo.toml` (workspace) and `src-tauri/tauri.conf.json`.
2. Add a section to `CHANGELOG.md`.
3. Build: `export CXXFLAGS="-D_LIBCPP_DISABLE_AVAILABILITY"; npx tauri build`.
4. Pack: `hdiutil create -volname showcore -srcfolder target/release/bundle/macos/showcore.app -ov -format UDZO showcore-<version>-macos-x64.dmg`.
5. Tag and publish: `git tag v<version> && git push --tags && gh release create v<version> showcore-<version>-macos-x64.dmg --notes-file <notes>`.

The workflow in `.github/workflows/release.yml` builds and attaches the apps for you when a `v*` tag is pushed. It has not been run yet.
