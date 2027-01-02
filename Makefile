.DEFAULT_GOAL := run
.PHONY: run dev build check test fmt help tools setup

APP := target/debug/netscope
SETUP := $(CURDIR)/src-tauri/linux/setup.sh

run: build setup ## Build lalu buka aplikasi (default: cukup "make")
	./$(APP)

dev: node_modules/.package-lock.json setup ## Buka aplikasi dengan muat ulang otomatis saat kode berubah
	npm run tauri dev

build: node_modules/.package-lock.json ## Build aplikasi tanpa membukanya
	npx tauri build --debug --no-bundle

# Kata sandi administrator hanya diminta jika belum disiapkan. Jika dibatalkan, aplikasi tetap dibuka.
setup: ## Siapkan firewall dan port 53 di komputer ini
	@sh "$(SETUP)" check || pkexec /bin/sh "$(SETUP)" allow \
		|| echo "Firewall dan port 53 belum disiapkan, jadi data dari router dan perangkat lain mungkin tidak masuk. Jalankan \"make setup\" untuk mencoba lagi."

test: node_modules/.package-lock.json dist/index.html ## Jalankan semua tes
	npm run test
	cargo test --workspace

check: test ## Tes, lint, dan pemeriksaan format
	npm run lint
	npm run typecheck
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings

fmt: ## Rapikan format kode Rust
	cargo fmt --all

help: ## Tampilkan daftar perintah
	@awk -F ':.*## ' '/^[a-z]+:.*## / { printf "  make %-7s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

tools:
	@command -v npm >/dev/null || { echo "Node.js belum terpasang. Lihat docs/BUILD_LINUX.md"; exit 1; }
	@cargo --version >/dev/null 2>&1 || { echo "Rust belum siap. Jalankan: rustup default stable"; exit 1; }
	@pkg-config --exists webkit2gtk-4.1 || { echo "webkit2gtk-4.1 belum terpasang. Lihat docs/BUILD_LINUX.md"; exit 1; }

# Dependency UI hanya dipasang ulang jika package-lock.json berubah.
node_modules/.package-lock.json: package-lock.json | tools
	npm ci
	@touch $@

dist/index.html:
	npm run build
