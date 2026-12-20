# Releasing Toki

What to run, in order, to cut a release, and what to do when a step fails.

## What a release is

A `v*` tag pushed to the repository runs `release.yml`. Toki is published for the Mac alone, since its calendars are read through the Mac's EventKit: two package jobs build it for macOS (both architectures, from the Apple Silicon runner), then one `release` job creates the GitHub Release as a draft, with the tag's section of `CHANGELOG.md` as its notes, and attaches the installers under stable names:

| asset | built by | signed |
|---|---|---|
| `Toki-mac-arm64.dmg`, `Toki-mac-x64.dmg` | CI, then replaced from the signer's Mac | Developer ID, notarized, stapled |

The names never change, so `releases/latest/download/<name>` links stay valid.

## One-time setup on a Mac

- Rust via rustup, plus `rustup target add x86_64-apple-darwin`.
- `cargo install cargo-packager --version 0.11.8 --locked`, the version `release.yml` pins.
- Xcode or its command line tools (`codesign`, `hdiutil`, `notarytool`, `stapler`).
- A `Developer ID Application` certificate in the login keychain (`security find-identity -v -p codesigning` lists it); `SIGN_IDENTITY` names one when there are several.
- The notarytool keychain profile `notarytool-profile` (`xcrun notarytool store-credentials notarytool-profile` once, with the Apple ID, an app-specific password and the team ID); `NOTARY_PROFILE` names another.
- `gh auth login` with write access to the repository.
- For the Windows type check: `brew install mingw-w64` and `rustup target add x86_64-pc-windows-gnu`.
- For the disk image's background and the installer's splash: Python with Pillow (`uv run --with pillow …`) and LXGW WenKai Medium in `~/Library/Fonts`.

## Each release

### 1. Bump the version

`version = "X.Y.Z"` in the root `Cargo.toml`; both crates inherit it. Write the same number in the lock's two entries, `toki-app` and `toki-core`, by hand, before anything builds, then check that the lock agrees with the manifests without letting Cargo change it (`--locked` stops with an error where it would) and that nothing else moved:

```
cargo metadata --locked --format-version 1 >/dev/null && git diff --stat Cargo.lock
```

Left to Cargo, a member's new version unlocks the members' own dependencies, and the gpui named by its repository alone is fetched again at its newest commit, which need not build.

### 2. Write the changelog section

`## vX.Y.Z` at the top of `CHANGELOG.md`, for the person installing the app: a numbered list, a topic in bold and one sentence, small fixes under **Fixes**, ten items at most. `scripts/release-notes.sh X.Y.Z` prints what the release page will show.

When the release changes what the README's picture shows (a part, its place, its keys, how it is brought in), change the drawing in `scripts/readme/readme.html` and run `scripts/make-readme-gif.sh`, then commit `.github/readme.gif` with the rest.

### 3. Check it before the tag

Commit the bump and the changelog, then:

```
caffeinate -d -t 14400 &             # the display stays on, so the screen stays unlocked
scripts/release-check.sh X.Y.Z
```

The notary credential is out of reach while the screen is locked (When something fails). An agent starts `caffeinate` as a background command of its own. Do not tag until the check says "ready to tag".

### 4. Push, wait for the tests, then tag

```
git push origin HEAD:main            # starts rust.yml on all six runners
gh run list --workflow rust --limit 1
gh run watch <run-id> --interval 60 --exit-status
git tag -a vX.Y.Z -m "Toki vX.Y.Z"
git push origin refs/tags/vX.Y.Z
```

The tag starts `release.yml`, about twenty minutes, ending in a draft. Watch it with `gh run list --workflow release --limit 3` and `gh run watch <run-id> --interval 60`.

### 5. Build, sign and notarize the Mac images here

From the tagged commit, while CI runs:

```
cargo build --release --locked -p toki-app
cargo build --release --locked -p toki-app --target x86_64-apple-darwin
scripts/release-mac.sh --no-build --notarize
scripts/release-mac.sh --no-build --notarize --target x86_64-apple-darwin
```

Each run ends with `built dist/Toki-mac-<arch>.dmg (X.Y.Z, <arch>, signed, notarized)`. Check each run's exit code and last line, not output piped through `tail`.

### 6. Install and run it on Windows and Linux

Skipped while only the Mac is published. Once they are, in VMs, from the draft itself:

```
gh release download vX.Y.Z --dir dist/try --pattern 'Toki-windows-*-setup.exe' --pattern 'Toki-linux-arm64.*'
```

- **Windows**: mark each copied installer as downloaded (``Set-Content <file> -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"``), run it, and see what SmartScreen shows, then the splash and the window. Both architectures (ARM Windows runs x64 emulated).
- **Linux**: `sudo apt install ./Toki-linux-arm64.deb`, open it from the app grid; make the AppImage executable and run it. A terminal beside each shows no error.
- In each: the item opens the calendar and puts it away, a right click shows the menu, the settings open, and the Dock icon goes as they close. Start an app the person's way (Explorer, the app grid), not from the VM tool's command runner, whose job ends the app with the command.

A package that does not install or open is a reason to stop and redo from step 3.

### 7. Put them on the release and publish it

```
scripts/release-publish.sh X.Y.Z
```

It refuses until the release workflow for the tag has succeeded and both images are notarized, stapled and newer than the tag's commit; then uploads them over CI's, downloads them back and compares checksums, checks them as Gatekeeper will, and publishes the draft as the latest release. The release is not done until it prints "published with notarized Mac images".

### 8. Install the release build here

```
hdiutil attach -nobrowse dist/Toki-mac-arm64.dmg
ditto "/Volumes/Toki vX.Y.Z/Toki.app" /Applications/Toki.app.new
mv /Applications/Toki.app "$TMPDIR/Toki.app.old" && mv /Applications/Toki.app.new /Applications/Toki.app
rm -rf "$TMPDIR/Toki.app.old"
hdiutil detach "/Volumes/Toki vX.Y.Z"
```

Beside the old bundle and renamed into place, never copied over it: the installed app may be running, and a copy over a running app's executable can end it.

### 9. Delete the compiled files

```
scripts/release-clean.sh
```

Every time, without being asked, once step 7 printed its line and the installed copy opens. It deletes `target/` and `dist/`, fails if Spotlight finds a second `Toki.app`, and, when the agent is the dev build's child, hands over to the installed copy once the turn is over: say so in the reply.

## The people still on MiniCalendar

Every installed MiniCalendar (v1.6.2 and before) reads `appcast.xml` from this repository's `main`, under the repository's old names, which GitHub sends on to the new one. So the file stays at the root of `main`, the releases v1.5.0 to v1.6.2 stay with their files, and no repository named MiniCalendar is made again under `alkaline-software` or `pingfan-hu`, which would end the redirect.

Toki has another bundle id and its own updater, so MiniCalendar is never handed a Toki build to install. It is told instead: an entry marked `sparkle:informationalUpdate`, with a link and no `enclosure`, shows its words and one button, which opens Toki's download page. Tried on December 20, 2026 on a copy of MiniCalendar v1.6.2 reading a feed on this Mac (the copy under a bundle id of its own, signed with the Developer ID, with a key in `SUPublicEDKey`, which Sparkle wants of a feed that is not https).

The entry goes to `main` only after v1.7.0 is published, since the feed is live the moment it is pushed and the link is to the latest release. It stands first in `appcast.xml`, over "Latest release":

```xml
        <!-- MiniCalendar goes on as Toki: told here, with nothing to install. -->
        <item>
            <title>MiniCalendar is now Toki</title>
            <link>https://github.com/alkaline-software/toki/releases/latest</link>
            <sparkle:version>1.7.0</sparkle:version>
            <sparkle:shortVersionString>1.7.0</sparkle:shortVersionString>
            <sparkle:informationalUpdate></sparkle:informationalUpdate>
            <description><![CDATA[
                <h2>MiniCalendar is now Toki</h2>
                <p>Toki is the same calendar, rebuilt: reminders you can tick off, details with links that open, frosted glass, fonts of your choice and eight languages.</p>
                <p>It is an app of its own, so download it once from the page that opens. macOS will ask for your calendars and reminders again. Then move MiniCalendar to the Trash.</p>
                <p>MiniCalendar 现已更名为 Toki，请从打开的页面下载一次。首次打开时，macOS 会再次询问日历和提醒事项的权限。之后即可将 MiniCalendar 移到废纸篓。</p>
            ]]></description>
            <pubDate>Sun, 20 Dec 2026 12:00:00 +0000</pubDate>
        </item>
```

## Redoing a release under the same tag

Delete the release and the tag on both sides, cancel a run still going, then repeat from step 3 with the new commit; the images are rebuilt, tried and published again:

```
gh release delete vX.Y.Z --yes
git tag -d vX.Y.Z
git push origin :refs/tags/vX.Y.Z
```

An agent's auto mode refuses these as destructive unless the person allowed them; otherwise the person runs them.

## Signing in CI

With five repository secrets, `release.yml` signs and notarizes the Mac images itself; step 5 goes, and step 7 is `gh release edit vX.Y.Z --draft=false --latest`:

```
security export -k login.keychain-db -t identities -f pkcs12 -P "<passphrase>" -o /tmp/cert.p12
gh secret set MACOS_CERTIFICATE_P12 < <(base64 -i /tmp/cert.p12)
gh secret set MACOS_CERTIFICATE_PASSWORD --body "<passphrase>"
gh secret set APPLE_ID --body "<Apple ID email>"
gh secret set APPLE_APP_PASSWORD --body "<app-specific password>"
gh secret set APPLE_TEAM_ID --body "<team id>"
rm /tmp/cert.p12
```

## Signing on Windows

Azure Artifact Signing: an account (Basic), identity validation with a government ID, a Public Trust certificate profile, and an app registration given the Certificate Profile Signer role. Then:

```
gh secret set AZURE_TENANT_ID --body "<tenant id>"
gh secret set AZURE_CLIENT_ID --body "<client id>"
gh secret set AZURE_CLIENT_SECRET --body "<client secret>"
gh variable set ARTIFACT_SIGNING_ENDPOINT --body "https://<region>.codesigning.azure.net/"
gh variable set ARTIFACT_SIGNING_ACCOUNT --body "<account name>"
gh variable set ARTIFACT_SIGNING_PROFILE --body "<certificate profile name>"
```

The client secret expires within two years. `Get-AuthenticodeSignature .\Toki-windows-x64-setup.exe` says whether an installer is signed.

## The stores

- **App Store**: the template has no iPhone or iPad build. Only when the person decides the product goes to the App Store for them is one added; from then on every release includes it, and the product keeps everything of it in a `docs/ios.md` of its own, and sends its build, its page and its review from the tagged commit, before step 9.
- **Microsoft Store**: reserve the name in Partner Center, then `gh variable set STORE_IDENTITY_NAME`, `STORE_PUBLISHER` and `STORE_PUBLISHER_NAME` from Product identity. After step 7, `gh run download <run-id> --pattern 'store-*' --dir dist/store` and submit both packages; give the reason for `unvirtualizedResources`.
- **Snap Store**: register the name at snapcraft.io and ask for classic confinement on the forum. Then `snapcraft export-login --snaps=toki --acls package_access,package_push,package_update,package_release - | gh secret set SNAPCRAFT_STORE_CREDENTIALS` and `gh variable set SNAP_CHANNEL --body stable`; every release run uploads both snaps from then on.

## When something fails

Every failure met while cutting a release gets a line here once it is solved, with what would have caught it.

- **"No Keychain password item found for profile"** while the profile is in place: the screen is locked, and the profile's keychain opens only while it is unlocked. Keep the display on (step 3) and notarize while the person is at the Mac.
- **gpui's build fails, or the lock names other commits, after a version bump**: Cargo re-resolved the members' dependencies and fetched gpui's newest commit. Put back the lock as the last commit has it and write the new version in its two entries by hand (step 1).
- **A test passes here and fails on Windows or Linux**: wait for `rust.yml` before tagging (step 4).
- **"API rate limit exceeded" from `gh`** (Emaki v0.7.0 and Kotoba v0.2.0, released together): GitHub allows an account 5,000 requests an hour, shared by every tool signed in to it (`gh`, each agent's session, GitHub Desktop), and `gh run watch` asks every 3 seconds unless told otherwise, several requests each time, so two releases watched at once spent the hour and publishing was refused until it reset. Step 4 watches once a minute (`--interval 60`); keep to one watcher a run, and a loop of your own that asks GitHub waits a minute between asks too. `gh api rate_limit` says what is left and does not count against it.
- **The Windows job cannot find a type**: a line used on every platform leans on something gated for Unix; `release-check.sh` runs the type check that finds it.
- **`hdiutil create` fails with "Resource busy"** on a runner: `release-mac.sh` tries five times; re-run only that job with `gh run rerun <run-id> --failed`.
- **Finder "AppleEvent timed out (-1712)"**: allow the terminal to control Finder (Privacy & Security, Automation) and run again.
- **Notarization rejected**: `xcrun notarytool log <submission-id> --keychain-profile notarytool-profile`; look for a binary without the hardened runtime.
- **The Mac images on the release are ad-hoc signed**: step 7 was skipped. `spctl -a -vv /Applications/Toki.app` must say "Notarized Developer ID".
- **Two Tokis in Launchpad or Spotlight**: `mdfind "kMDItemFSName == 'Toki.app'"`; keep only `/Applications/Toki.app`.
