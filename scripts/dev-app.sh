#!/bin/sh
# Start the build in target/debug as the system starts an app, not as a
# shell starts a program.
#
#   scripts/dev-app.sh [arguments for `open`]
#
# On a Mac a bare executable is nobody's app. Opened from the Dock or the
# Finder it is run inside the default terminal app, in a window of that
# app, and it and everything it starts carry that terminal's marks from
# then on: its bundle identifier, its ssh agent's socket. Started from an
# agent's shell it inherits the same from whatever started that shell. So
# the build goes in a bundle of its own,
# target/debug/dev.noindex/Toki.app, and is opened through the system
# with an environment that holds only what a Dock launch has.
#
# The folder's name ends in ".noindex", which Spotlight passes by: in
# target/debug itself the bundle is indexed, and Launchpad and Spotlight
# list a second Toki beside the installed one.
#
# The bundle is signed with a signing identity of the developer's when the
# keychain has one (SIGN_IDENTITY, else the first "Developer ID
# Application"). macOS keeps what an app was allowed (the Documents
# folder, the Desktop) by who signed it; a build signed by nobody is a new
# app each time it is built, and the system asks again at every launch
# after a build. With no identity it is signed by nobody and does ask.
# The executable is a copy, since signing writes into the file. It is
# signed as a release is, hardened and with the same entitlements: without
# them the system refuses the calendar with no question asked.
#
# Elsewhere the build is simply run.

cd "$(dirname "$0")/.." || exit 1
bin=target/debug/Toki
[ -x "$bin" ] || { echo "no $bin: cargo build -p toki-app" >&2; exit 1; }
[ "$(uname)" = Darwin ] || exec "./$bin"

app=target/debug/dev.noindex/Toki.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
rm -f "$app/Contents/MacOS/Toki"
cp -c "$bin" "$app/Contents/MacOS/Toki" 2>/dev/null || cp "$bin" "$app/Contents/MacOS/Toki"
cp -f crates/toki-app/assets/icon/icon.icns "$app/Contents/Resources/Toki.icns"
# The words of the system's questions in every language.
cp -R crates/toki-app/macos/locales/. "$app/Contents/Resources/"
# The dev build has an identifier of its own, so the system keeps its
# permissions and its windows apart from the installed copy's.
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Toki</string>
  <key>CFBundleDisplayName</key><string>Toki</string>
  <key>CFBundleIdentifier</key><string>com.alkalinesoftware.toki.dev</string>
  <key>CFBundleVersion</key><string>0</string>
  <key>CFBundleShortVersionString</key><string>dev</string>
  <key>CFBundleExecutable</key><string>Toki</string>
  <key>CFBundleIconFile</key><string>Toki</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleLocalizations</key><array><string>en</string><string>zh-Hans</string><string>zh-Hant</string><string>ja</string><string>ko</string><string>fr</string><string>de</string><string>es</string></array>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>Calendar File</string>
      <key>CFBundleTypeRole</key><string>Editor</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>com.apple.ical.ics</string><string>com.apple.ical.vcs</string></array>
    </dict>
  </array>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Calendar Subscription</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>CFBundleURLSchemes</key><array><string>webcal</string><string>webcals</string></array>
    </dict>
  </array>
  <key>NSCalendarsFullAccessUsageDescription</key><string>Toki shows your events on their days.</string>
  <key>NSRemindersFullAccessUsageDescription</key><string>Toki shows your reminders and ticks them off when you do.</string>
</dict>
</plist>
PLIST

identity="${SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Developer ID Application: [^"]*\)".*/\1/p' | head -1)}"
codesign --force --options runtime --entitlements crates/toki-app/macos/Toki.entitlements --sign "${identity:--}" "$app" >/dev/null 2>&1 || codesign --force --sign - "$app" >/dev/null 2>&1

# The Dock keeps the picture it first had of a bundle until the bundle's own
# folder changes, which a new file inside it does not do: an icon drawn
# again stayed the old one there.
touch "$app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$app" 2>/dev/null

# `open` hands the app the opener's environment, so the opener's is made
# the one the Dock would give: no shell's PATH, no terminal's marks, the
# system's own ssh agent. TOKI_* go through, for a probe copy with a
# home of its own.
set -- "$@" "$app"
# shellcheck disable=SC2046 # each TOKI_ variable is one word on purpose
exec env -i \
    HOME="$HOME" USER="$USER" LOGNAME="${LOGNAME:-$USER}" SHELL="${SHELL:-/bin/zsh}" \
    PATH=/usr/bin:/bin:/usr/sbin:/sbin \
    TMPDIR="$(getconf DARWIN_USER_TEMP_DIR)" \
    SSH_AUTH_SOCK="$(launchctl getenv SSH_AUTH_SOCK)" \
    $(env | grep -E '^TOKI_[A-Z_]+=' | grep -v ' ') \
    /usr/bin/open -n "$@"
