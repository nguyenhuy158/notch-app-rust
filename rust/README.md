# Notch for macOS in Rust

On Apple Silicon, download the ZIP, extract **Notch.app**, and move it into Applications. [macOS Rust release](https://github.com/nguyenhuy158/notch-app-rust/releases/tag/macos-v0.13.0)

To install or update from source, build the app in your Applications folder with `python3 rust/install.py` from the repository root. The installer also upgrades the previous Roost Rust.app. To build a separate local bundle:

```sh
./rust/bundle.sh "/tmp/Notch.app"
open "/tmp/Notch.app"
```

Send a local card to the running app from a script. Cards with the same ID update in place. Click a card with `--open URL` to open its destination. Disable delivery under Appearance → Alerts from notch push.

```sh
~/Applications/Notch.app/Contents/MacOS/notch push "Exporting" --body "Rendering frames" --id export --progress 40
~/Applications/Notch.app/Contents/MacOS/notch push "Export complete" --id export --progress 100
~/Applications/Notch.app/Contents/MacOS/notch push --clear --id export
```

For an activity that stays in the collapsed wings, use `live`. A start without `--id` prints a new ID. Click the activity chip in the expanded header to see, open or remove activities. Appearance → Live activities disables them.

```sh
NOTCH=~/Applications/Notch.app/Contents/MacOS/notch
job=$("$NOTCH" live start "Export" --icon hammer.fill --progress 0)
"$NOTCH" live update --id "$job" --progress 65 --state "Rendering"
"$NOTCH" live end --id "$job" --state "Ready" --dismiss 8
"$NOTCH" live run "Compile" -- cargo build
```

Hover at the top center of the display with a notch, or the primary display when none has one. The music tab includes a seven-day calendar. Select the shelf tab to collect files, or drag files onto the notch. Open Sound for audio devices, System for live resource use, or Camera mirror for a preview. Turn the camera on from the mirror tab. Switching tabs or collapsing the panel stops capture.

Open the speech-bubble button on a supported music track to see lyrics. Click a synchronized line to seek. The expand button opens lyrics on the display under the pointer. Press K to highlight sung characters on synchronized lyrics, Space to play or pause, or Escape to close the reader. To lower the singer, enable Karaoke and download the optional 33 MB model. Use the Vocals slider or V to control the mix. The model runs on the Mac and lowering vocals uses System Audio Recording for the playback app. The **Look up lyrics on LRCLIB** checkbox in Appearance controls whether opening lyrics sends the song title, artist, album and duration. Cached lyrics remain available offline. Apple Music can also provide lyrics embedded in the track.

Use the timer and coffee-cup buttons on the right to start a focus session or keep the Mac awake. The moon on the music tab sets a sleep timer.

Open **Claude usage** and choose **Copy statusLine entry** to connect Claude Code. Merge the copied entry into Claude Code’s settings. After the next message, the panel shows the five-hour and weekly limits. Choose **Claude usage** for a collapsed wing in Appearance to see the percentage while the notch is closed.

Open the gear to change the theme, expanded size, and display. Choose the notched display, the primary display, or the display with the pointer. In pointer mode the panel stays put while expanded. In Cassette, drag across the tape to seek. Pixel shows song progress as EXP. In Béret, click a stamped date to open its agenda or use the arrows to change month.

For development, run `cargo run --release` in this directory. The full Swift app and list of features are in the [root README](../README.md).

Open the gear menu and choose **Chirp review** to connect a Chirp account. The token is stored in Keychain. Downloaded cards can be reviewed offline. Results sync when connected again. The wing selectors include **Chirp cards due**.
