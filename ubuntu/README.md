# Notch for Ubuntu

Notch sits at the top center of the primary display's work area. Hover to expand, or launch Notch again to toggle it. Move the pointer away or press Escape to collapse. The expanded panel includes a Quit button.

## Install

On Ubuntu 24.04, install the Debian package matching your architecture and launch **Notch** from Applications.

```sh
sudo apt install ./notch_0.1.0_$(dpkg --print-architecture).deb
```

X11 placement works directly. On Ubuntu GNOME 46 Wayland, enable the bundled extension once. A fresh login may be needed for GNOME Shell to discover a newly installed system extension.

```sh
gnome-extensions enable notch-placement@nguyenhuy158.github.io
```

The extension positions the GTK window below the GNOME top bar. With the extension disabled, the Wayland compositor places the window.

## Build

```sh
sudo apt install build-essential cargo rustc libgtk-3-dev dpkg-dev
./ubuntu/package.sh dist
```
