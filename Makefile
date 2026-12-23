.PHONY: help version build dev test lint fmt run install package clean \
	release-patch release-minor release-major release-auto

VERSION := $(shell grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')
OS      := $(shell uname -s | tr '[:upper:]' '[:lower:]')
ARCH    := $(shell uname -m)
PKG     := ph-v$(VERSION)-$(OS)-$(ARCH)

help:
	@echo "PH v$(VERSION) — Available targets:"
	@echo "  make version        Print current Semantic Version"
	@echo "  make build          Compile release binary (target/release/ph)"
	@echo "  make install        Build release binary and install to ~/.cargo/bin/ph"
	@echo "  make package        Create dist/$(PKG).tar.gz + .sha256"
	@echo "  make test           Run unit tests (cargo test)"
	@echo "  make lint           Run clippy with -D warnings"
	@echo "  make fmt            Check formatting (cargo fmt --check)"
	@echo "  make dev            Run via cargo run"
	@echo "  make release-patch  Lint + test + SemVer patch bump, commit & tag"
	@echo "  make release-minor  Lint + test + SemVer minor bump, commit & tag"
	@echo "  make release-major  Lint + test + SemVer major bump, commit & tag"
	@echo "  make release-auto   Lint + test + SemVer bump from Conventional Commits"
	@echo "  make clean          Remove target/ and dist/"

version:
	@echo "$(VERSION)"

build:
	cargo build --release

dev:
	cargo run --

test:
	cargo test

lint:
	cargo clippy --all-targets -- -D warnings

fmt:
	cargo fmt --check

run:
	cargo run --release --

install: build
	cargo install --path . --force

package: build
	@mkdir -p "dist/$(PKG)"
	@cp target/release/ph README.md CHANGELOG.md "dist/$(PKG)/"
	@cp -r hooks "dist/$(PKG)/hooks"
	@tar -czf "dist/$(PKG).tar.gz" -C dist "$(PKG)"
	@if command -v sha256sum >/dev/null 2>&1; then \
		sha256sum "dist/$(PKG).tar.gz" > "dist/$(PKG).tar.gz.sha256"; \
	else \
		shasum -a 256 "dist/$(PKG).tar.gz" > "dist/$(PKG).tar.gz.sha256"; \
	fi
	@echo "Packaged: dist/$(PKG).tar.gz"

clean:
	cargo clean
	rm -rf dist

release-patch release-minor release-major release-auto: release-%: lint test
	python3 scripts/bump-version.py $*
	@ver=$$(grep -m1 '^version' Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/'); \
	git add Cargo.toml Cargo.lock CHANGELOG.md && \
	git commit -m "chore(release): v$$ver" && \
	git tag "v$$ver" && \
	echo "Tagged v$$ver. Run: git push origin main --follow-tags"
