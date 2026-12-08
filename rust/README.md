# Roost for macOS in Rust

From the repository root, build a new local app bundle with the media adapter and calendar usage description:

```sh
./rust/bundle.sh "/tmp/Roost Rust.app"
open "/tmp/Roost Rust.app"
```

Hover at the top center of the main screen. The music tab includes a seven-day calendar. Select the shelf tab to collect files, or drag files onto the notch. Calendar access is requested when you select the calendar permission control.

For development, run `cargo run --release` in this directory. The full Swift app and list of features are in the [root README](../README.md).
