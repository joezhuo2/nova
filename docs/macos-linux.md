# macOS and Linux

Releases also carry `nova-VERSION-macos-arm64.tar.gz` and
`nova-VERSION-linux-x64.tar.gz`: unpack one and run `./nova`. They are plain
binaries with no `.app` bundle, package or signature; on macOS, clear the
download quarantine first with `xattr -d com.apple.quarantine nova`.

What is different there:

- No tray, splash or global show hotkey. Closing the window quits Nova (it
  asks first while agents are working), and Settings has no **Launch at
  login**.
- Settings live in `~/Library/Application Support/nova` on macOS and in
  `$XDG_CONFIG_HOME/nova` (else `~/.config/nova`) on Linux. A second launch
  hands over to the Nova already running.
- Notifications come from `osascript` (macOS) or `notify-send` (Linux) and have
  no Allow or Deny buttons.
- API keys are kept in the Keychain through `security` (macOS), or in the
  system keyring through `secret-tool` after `zenity` asks for them (Linux).
- Deleting a session, skill or memory file moves it to the Trash through Finder
  (macOS) or `gio trash` (Linux); without them the delete fails and the file
  stays.
- The terminal tab runs your `$SHELL` in a pseudo-terminal. Dictation, voice
  chat and the preview are Windows only.
- The iOS Simulator view and its agent tools are macOS only and need Xcode;
  tapping also needs AXe (`brew install cameroncooke/axe/axe`). A test on
  GitHub's Mac covers them; nobody has tried them by hand.
- Updates are found as on Windows; installing one opens its release page.
- Shortcuts use Ctrl on macOS too.
- Children of Nova end when it quits, not when it crashes or is killed.
- On Linux, Nova needs these libraries and tools:
  `sudo apt install libxkbcommon-x11-0 libwayland-client0 libxcursor1 libxi6 mesa-vulkan-drivers xdg-utils libnotify-bin libsecret-tools zenity libglib2.0-bin`.
