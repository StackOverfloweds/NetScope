# Build di Linux

Status: pustaka dan build binary tersedia. Paket (AppImage, DEB, RPM, PKGBUILD) diuji di Phase 7.

Arch / CachyOS:

    sudo pacman -S --needed rustup nodejs npm webkit2gtk-4.1 base-devel openssl librsvg libayatana-appindicator

Ubuntu 22.04+ / Debian 12+ / Linux Mint 21+:

    sudo apt install build-essential libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev

Fedora:

    sudo dnf install webkit2gtk4.1-devel openssl-devel libappindicator-gtk3-devel librsvg2-devel libxdo-devel
    sudo dnf group install c-development

Build:

    npm ci
    npx tauri build --no-bundle

Hasil: `target/release/netscope`.
