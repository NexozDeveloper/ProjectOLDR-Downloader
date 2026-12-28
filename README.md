# ProjectOLDR Downloader

A small Rust and Tauri app that downloads the latest `ProjectOLDR.exe` from the GitHub releases, shows the progress in megabytes, verifies the checksum when GitHub provides one and asks whether to launch it.

## Requirements

- Windows 10 or 11
- Rust with the MSVC toolchain
- Visual Studio Build Tools with the Desktop development with C++ workload
- WebView2 Runtime (already included on Windows 11 and most Windows 10 PCs)

## Build

```
cargo install tauri-cli --version "^2.0" --locked
cargo tauri build --no-bundle
```

The result is `src-tauri\target\release\ProjectOLDR-Downloader.exe`. Copy it to `files\storages\ProjectOLDR-Downloader.exe` on the website.

To try it while developing, run `cargo tauri dev`.
