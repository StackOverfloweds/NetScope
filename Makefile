.DEFAULT_GOAL := run
.PHONY: run dev build check test fmt help tools firewall

APP := target/debug/netscope
FIREWALL := $(CURDIR)/src-tauri/linux/firewall.sh

run: build firewall ## Build lalu buka aplikasi (default: cukup "make")
	./$(APP)

dev: node_modules/.package-lock.json firewall ## Buka aplikasi dengan muat ulang otomatis saat kode berubah
	npm run tauri dev

build: node_modules/.package-lock.json ## Build aplikasi tanpa membukanya
	npx tauri build --debug --no-bundle

# Kata sandi administrator hanya diminta jika aturannya belum ada. Jika dibatalkan, aplikasi tetap dibuka.
firewall: ## Izinkan router dan perangkat jaringan privat lewat firewall komputer ini
	@sh "$(FIREWALL)" check || pkexec /bin/sh "$(FIREWALL)" allow \
		|| echo "Firewall belum diizinkan, jadi data dari router dan perangkat lain tidak bisa masuk. Jalankan \"make firewall\" untuk mencoba lagi."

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
