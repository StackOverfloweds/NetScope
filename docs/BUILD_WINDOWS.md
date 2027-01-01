# Build di Windows

Status: build binary diperiksa oleh CI. Installer (MSI, NSIS) diuji di Phase 7.

Kebutuhan:

- Windows 10 atau 11
- Microsoft C++ Build Tools ("Desktop development with C++")
- WebView2 Runtime (umumnya sudah ada di Windows 10 dan 11)
- Rust stable (MSVC) dan Node.js 22.22+

Build:

    npm ci
    npx tauri build --no-bundle

Hasil: `target\release\netscope.exe`.
