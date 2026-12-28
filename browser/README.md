# Smooth Audio Mixer

## Windows

Build the desktop program and optional native host with `cargo build --locked --release -p smooth-shell` on Windows 11 x64. Use `smooth.exe --audio` to open the integrated mixer in the main shell. The bar context menu and the compact mixer heading also open it. For a standalone panel beside a running copy of Smooth, run `smooth.exe --mixer`. It uses the AudioMixer subfolder and exits with the panel. Audio changes still affect Windows. In the full shell, open the sound panel with **Win+Ctrl+V** or the arrow on the Sound tile. In `--try` use the tile, since Windows keeps its shortcuts.

- The first two device selectors change Windows defaults for console, multimedia and communications. Microphone mute and level affect **every app on that device**. Moving the microphone slider never unmutes it.
- **Apps** groups current playback and capture sessions by executable. Expand an app to see both selectors, even if only one direction is in use. Playbacks are scoped to an endpoint. Secondary active outputs have their own sliders. An open capture session does not necessarily mean a meeting is transmitting.
- Smooth reads Windows 11 per-app preferences while the mixer is open. Selecting an endpoint changes only that direction. Select **Default** to clear the preference. Apps may override preferences or apply them only when a stream restarts. Windows can retain these choices after Smooth exits. A session without an addressable Windows identity (including PID 0 system sounds) links to Windows settings.
- For a read-only report use `cargo run --locked -p smooth-platform --example probe -- mixer`. The report may include local device IDs and executable paths. Keep it private.

## Mixer previews

<img src="../docs/images/mixer-dark.png" width="250" alt="Per-app input and output in dark mode"> <img src="../docs/images/mixer-light.png" width="250" alt="Per-app input and output in light mode"> <img src="../docs/images/mixer-de.png" width="250" alt="German controls in light mode">

## Chrome and Edge on Windows

1. Put the compiled `smooth-audio-host.exe` in a stable location. In PowerShell from the project root, run `.\browser\register.ps1 -HostPath .\target\release\smooth-audio-host.exe`. This registers the host for the current user in Chrome and Edge, writes a manifest and a random pipe name in `%LOCALAPPDATA%\Smooth`. Use the actual build path if different.
2. Restart Smooth using its standard data folder. A normal shell using a custom `SMOOTH_HOME` will not listen. The dedicated `--mixer` mode also supports the bridge. Run one mixer-enabled copy at a time.
3. In `chrome://extensions` or `edge://extensions`, enable developer mode and load the unpacked **browser/extension** directory. Requires Chromium 116+ with native messaging, offscreen and tabCapture APIs enabled. Managed browsers may disallow unpacked extensions. Use **Connect** in the popup to reconnect after restarting Smooth.
4. Play a tab. Expand the Edge or Chrome app in the mixer to see its tabs. A tab can be muted independently or focused by its label. **Show this tab in the mixer** also keeps a silent meeting visible until navigation. **Show tab titles** requests optional browser permission. With it off, Smooth receives anonymous labels. The language selector is independent from Smooth and defaults to the browser language.
5. For independent volume, first click **Route tab audio** in the extension on that tab. The extension processes audio in memory using Web Audio. Choose a permitted output there or in Smooth. Use **Stop routing** to return to ordinary playback. Navigation, disconnect and capture failure end processing. The browser can resume playback on its normal device. Avoid testing with private meetings.
6. If no speaker list is available, the optional microphone button opens a permission page. Clicking the confirmation there requests a real microphone stream and immediately stops its tracks to enable device enumeration. The browser may retain permission until you revoke it. No microphone access is needed for ordinary tab mute. Some audio sources and managed browsers do not allow capture or output changes.

To remove, disable or remove the unpacked extension, run `.\browser\register.ps1 -Remove` and restart Smooth. The browser's extension permissions are managed by the browser. No service or network port is installed.

## Microphone integration

Meet and Teams Web use their own microphone controls. **Open tab for microphone settings** focuses the selected tab. A silent tab can be shown using the popup. Smooth does not assume that a browser-wide microphone session belongs to a particular tab.

For the opt-in, local WebRTC demo only, run `python -m http.server 8765 --bind 127.0.0.1 --directory browser/demo` and visit `http://127.0.0.1:8765/`. The demo uses two local peers and starts with transmission muted. Start explicitly, grant mic permission and switch microphones from Smooth. Stop before closing. The content script only forwards commands for this demo origin and path. No third-party meeting page is modified.

## Checks

For a read-only performance check, run `cargo run --profile fast --locked -p smooth-platform --example probe -- mixer-bench`. Compare equal device and session counts on the same machine. This measures the worker process, including 12 seconds of idle CPU and 50 sync round trips. It does not measure end-to-end audio latency.

Run `node browser/catalog.mjs --check` and `npm test --prefix browser` using Node 22+. The extension has no npm dependencies. Update translations in `crates/core/src/lang` then run `node browser/catalog.mjs`. The browser tests use simulated browser APIs and do not establish hardware compatibility.
