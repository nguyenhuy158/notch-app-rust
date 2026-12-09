# Notch for Ubuntu

On X11, Notch sits at the top center of the selected monitor and shares the top panel when collapsed. Hover to expand, or launch Notch again to toggle it. Move the pointer away or press Escape to collapse. The expanded panel shows the active MPRIS player, song, artist and local cover artwork. Click the cover to open the playing app when it supports this action. Use the transport controls or drag the progress bar to seek when the source supports it. The moon button pauses playback after a preset duration or at the end of the current song. Players with writable volume fade out before pausing.

Open **Lyrics** in the music panel to follow the current line. Select a timed line to seek in a compatible player. Settings → **Look up lyrics on LRCLIB** controls sending the track title, artist, album and duration. Cached lyrics remain available offline. Use the expand button beside the track title for full-screen lyrics. Space controls playback, K toggles karaoke highlighting for synced lyrics, and Escape returns to the notch.

Send a local notification to the running app with `notch push "Building package" --id build --progress 35`. Reuse the ID to update the card, or run `notch push --clear --id build` to remove it. Use `notch push --help` for options. **Settings → Show script notifications** controls these cards.

The left tabs open Music, Files, Mirror, Sound, System and Calendar. Use Settings on the right to collapse or quit Notch, or choose smart hover, a fixed delay, or click only. Smart hover opens when the pointer slows or pauses and ignores a quick pass.

On X11, **Settings → Clean keyboard** temporarily blocks typing across the desktop. Click the notch or tap Escape five times to unlock. The keyboard also unlocks after three minutes.

In the same menu, choose **Open to** to pick the first tab on each opening, or keep **Last used tab**. Choose **Tab order…** to drag navigation tabs into position, move a selected tab with the buttons, or restore the default order. Select **Save** to apply it. Dropping a file opens the shelf.

Use **Settings → Language** to follow the system language or choose **Tiếng Việt** or **English**. The change takes effect immediately and persists across restarts.

With **Network connection alerts** enabled, Notch reports sustained Internet loss and recovery from NetworkManager. Click a loss alert to open network settings.

### Live activities

Run `notch live start "Build" --id build --progress 0`, update it with `notch live update --id build --progress 75`, then finish with `notch live end --id build`. The collapsed wings show the active status. Open the list button to inspect activities, follow a link, or dismiss a row. `notch live run -- make` tracks a command and returns its exit status. See the [activity options](../docs/LIVE-ACTIVITY.md) for ETA, expiry, notifications and progress.


## Keyboard shortcut

In GNOME Settings, open **Keyboard → View and Customize Shortcuts → Custom Shortcuts**. Add **Toggle Notch** with the command `notch --toggle`, then record an unused key combination. In Xfce, use **Keyboard → Application Shortcuts** for the same command.

The first press launches and expands Notch. Later presses collapse or expand it. Change or remove the binding in the same desktop settings.

Select **Pixel** in the player style menu for arcade controls and a segmented EXP meter. Finishing at least 90% of a track before changing tracks or stopping earns a level for the session. Choose **Cassette** for a tape deck with winding reels and mechanical keys. Drag sideways across the tape to seek or click it to open a supported player. Choose **Van Gogh** for an oil-painted album cover and a painter that walks along a golden seek bar. Notch remembers the player style.

When playback starts, the collapsed notch shows the album thumbnail and animated bars. Album art also tints the edge while playing. On composited X11 desktops the glow extends below the notch. Toggle **Album artwork glow** in Settings. Pausing leaves a music note, and an active focus timer takes the right wing.

## File shelf

Select files and press Space or click **Quick Look** to preview them. Left and Right move through the selection. Use **System preview** for additional formats with GNOME Sushi.

Notch follows same-filesystem moves while running and can recover a rename within the last saved folder after restart. The original expiry date stays with the entry.

Open the folder button to view the shelf. Choose Pixel in the style menu to show inventory slots and a chest that opens as you drag items over it. Click the chest to add files. Cassette shows photos as instant prints, media as tapes, and documents as floppy disks. Click its tape slot to add files. Van Gogh collects files in a painted apple basket and reveals new items with brushstrokes. Drop local files or folders onto the notch, or use **Add files**. Click to select, Ctrl-click to toggle more items, and double-click to open. Drag the selection together, use Ctrl+A to select all, or press Delete to remove selected shelf entries. Choose **Remove from shelf after** to keep entries forever or expire them after 1, 7, or 30 days. The files remain in their original locations. Enable **Import screenshots** to add new PNG, JPEG or WebP images saved in the Screenshots folder under your desktop Pictures directory. On X11, the same switch also imports new image-only clipboard captures from Xfce Screenshooter, GNOME Screenshot, MATE Screenshot and Spectacle when their process owns the clipboard.

**Share files** copies selected files to the desktop clipboard or opens an email draft with attachments. Bluetooth appears when its sender is installed.

## System

Open the System tab to see CPU, memory, battery, network, root disk and CPU temperature. Readings update while the tab is visible. Battery and temperature depend on the sensors exposed by the kernel.

## Sound

Open the speaker button to select an output or microphone and adjust levels. Each playback stream has its own volume, mute and reset controls. The panel follows device and playback changes on PulseAudio or a PipeWire desktop running pipewire-pulse.

## Calendar

The Standard player shows the seven-day agenda alongside music, or below it on narrow displays. Open the calendar button for a full-width view of events from your enabled Evolution Data Server calendars. In the Vietnamese interface, the selected day also shows its lunar date and a countdown during the 60 days before Tết. Select a day, move between weeks or return to today. Join opens the event’s Meet, Zoom, Teams or Webex link in your default browser.

## Keep awake

Open the coffee cup to keep the desktop awake for 15 minutes to 8 hours, until the end of your workday, until a running desktop app exits, or until you turn it off. Options lets you set the workday end and the 10% battery cutoff. Laptop lid and battery changes use UPower. Desktop inhibition uses the GTK session manager or the freedesktop power manager and screen saver.

## Focus timer

Open the alarm button for a 15-, 25- or 50-minute focus session or a five-minute break. Pause, resume or cancel from the same menu. The collapsed notch shows the remaining minutes, and sessions survive restarting the app.

## Mirror

Open the webcam button and choose **Turn on the camera** to start the default Video4Linux webcam. The mirror also shows today’s next timed calendar event and its Join action when a meeting link is available. The camera samples locally twice per second to suggest framing or stronger lighting. Switch between a mirrored and true view. In Pixel style, choose **8-bit selfie** for a live pixel preview. **Save avatar** writes the portrait to Pictures/Roost and adds it to Files. In Van Gogh style, **Brushwork** paints the live view and **Paint my portrait** saves a full-size PNG to Pictures/Roost and Files. In Cassette style, **Snap** ejects a developing instant print and saves the full-size photo in both places. Turning off the camera, changing tabs or collapsing the notch releases it. **Edge light** cycles through soft, medium and strong warm screen borders, then off. The light stays on when the notch closes.

## Install

Download the Debian package matching your Ubuntu 24.04 architecture from [GitHub Releases](https://github.com/nguyenhuy158/notch-app-rust/releases), install it, then launch **Notch** from Applications.

```sh
sudo apt install ./notch_0.14.0_$(dpkg --print-architecture).deb
```

X11 placement works directly. On Ubuntu GNOME 46 Wayland, enable the bundled extension once. A fresh login may be needed for GNOME Shell to discover a newly installed system extension.

```sh
gnome-extensions enable notch-placement@nguyenhuy158.github.io
```

In Settings → Display, choose the primary display or the display under the pointer. The latter follows the pointer while collapsed and stays on its current display while open. On GNOME the collapsed notch shares the physical top edge with the clock. Its expanded toolbar sits below the clock and system indicators. With the extension disabled, the Wayland compositor places the window.

In Settings → Claude usage, copy the statusLine entry into your Claude Code settings to show the five-hour and weekly limits. Select Claude usage under Left wing or Right wing for a compact gauge.

## Build

```sh
sudo apt install build-essential cargo rustc libgtk-3-dev libwnck-3-dev libecal2.0-dev libgstreamer1.0-dev dpkg-dev
./ubuntu/package.sh dist
```
