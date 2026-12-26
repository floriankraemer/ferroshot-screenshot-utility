CARGO  ?= cargo
ARGS   ?=
DOCKER ?= docker
MUTANTS_EXCLUDE = --exclude '**/*tests.rs'
DOCKERFILE := docker/Dockerfile
LINUX_IMAGE := ferroshot-linux-builder

# Named volumes so the crate registry and the sccache store survive `--rm`.
# Both mountpoints belong to the image's cache group (gid 2000), which DOCKER_USER joins.
DOCKER_MOUNTS = -v "$(CURDIR)":/workspace -w /workspace \
	-v ferroshot-cargo-registry:/usr/local/cargo/registry \
	-v ferroshot-sccache:/sccache

# Run as the developer who owns the checkout, not root: `/workspace` is a bind
# mount, and a root container would leave `target/` owned by root on the host.
# HOME is redirected because the image's /root is not writable by this uid.
DOCKER_USER = --user $(shell id -u):$(shell id -g) --group-add 2000 -e HOME=/tmp
COVERAGE_IGNORE := ferroshot-gui/|icon-theme/src/lib.rs
COUPLING_CRATES := ferroshot-core ferroshot-app ferroshot-gui ferroshot-cli icon-theme ferroshot-record

RECORDING := ferroshot-gui/gstreamer
RUN_LINUX = $(DOCKER) run --rm --init $(DOCKER_USER) $(DOCKER_MOUNTS) $(LINUX_IMAGE)

.PHONY: help all debug build build-linux build-windows build-osx release gui cli test lint coupling audit fmt check coverage coverage-lcov mutants \
	linux-image test-container test-container-recording clean

.DEFAULT_GOAL := help

##@ General

## Show this help
help:
	@awk 'BEGIN { c_head = "\033[1;33m"; c_tgt = "\033[36m"; c_off = "\033[0m" } \
		/^##@/ { printf "\n%s%s%s\n", c_head, substr($$0, 5), c_off; next } \
		/^## / { desc = substr($$0, 4); next } \
		/^[a-zA-Z_-]+:/ { if (desc != "") printf "  %s%-18s%s %s\n", c_tgt, substr($$0, 1, index($$0, ":") - 1), c_off, desc; desc = "" }' \
		$(MAKEFILE_LIST)
	@echo

all: build

##@ Development

## Debug build of the whole workspace
debug:
	$(CARGO) build --workspace

## Optimized build of the whole workspace
release:
	$(CARGO) build --workspace --release

## Build and run the GUI (ferroshot-gui), e.g. make gui ARGS=--help
gui:
	$(CARGO) run --release -p ferroshot-gui -- $(ARGS)

## Build and run the console capture tool (ferroshot), e.g. make cli ARGS="-f -o /tmp/s.png"
cli:
	$(CARGO) run --release -p ferroshot-cli -- $(ARGS)

##@ Quality

## Run all tests on the host
test:
	$(CARGO) test --workspace

## Line coverage (needs cargo-llvm-cov); egui rendering in ferroshot-gui is excluded, target 85%
coverage:
	$(CARGO) llvm-cov --workspace --summary-only --fail-under-lines 85 \
		--ignore-filename-regex '$(COVERAGE_IGNORE)'

## Same measurement as coverage, written to lcov.info for CI uploads, without the threshold
coverage-lcov:
	$(CARGO) llvm-cov --workspace --lcov --output-path lcov.info \
		--ignore-filename-regex '$(COVERAGE_IGNORE)'

## Mutation tests (needs cargo-mutants), slow: make mutants ARGS="-p ferroshot-core"
mutants:
	$(CARGO) mutants $(MUTANTS_EXCLUDE) $(ARGS)

## Clippy with warnings as errors
lint:
	$(CARGO) clippy --workspace --all-targets -- -D warnings

## Coupling gate (needs cargo-coupling): no module cycles, health grade C or better per crate
coupling:
	@for crate in $(COUPLING_CRATES); do \
		echo "== $$crate"; \
		$(CARGO) coupling --check --no-git --max-critical=0 --max-circular=0 --min-grade=C crates/$$crate/src || exit 1; \
	done

## Advisories and warnings for Cargo.lock, new ones fail (needs cargo-audit and network access)
audit:
	$(CARGO) audit --deny warnings

## Format all crates
fmt:
	$(CARGO) fmt --all

## Everything CI checks (host)
check:
	$(CARGO) fmt --all --check
	$(MAKE) lint test coupling audit

## fmt, clippy and tests inside the Linux image
test-container: linux-image
	$(RUN_LINUX) sh -c 'cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && xvfb-run -a cargo test --workspace'

## The Linux recorder (feature gstreamer) in the same image: clippy, tests and a real recording of Xvfb
test-container-recording: linux-image
	$(RUN_LINUX) sh -c 'cargo clippy --workspace --all-targets --features $(RECORDING) -- -D warnings \
		&& FERROSHOT_E2E=1 xvfb-run -a -s "-screen 0 1280x720x24" \
		cargo test --workspace --features $(RECORDING) -- --include-ignored'

##@ Containers

## Build the Linux builder image (toolchain, GUI libs, Xvfb)
linux-image:
	$(DOCKER) build --target linux-builder -t $(LINUX_IMAGE) -f $(DOCKERFILE) .

##@ Release builds

## Linux and Windows artifacts (macOS needs a Mac: see build-osx)
build: build-linux build-windows

## Export dist/linux/ (ferroshot-gui, ferroshot) built in Docker
build-linux:
	$(DOCKER) buildx build --target linux-artifact -f $(DOCKERFILE) --output type=local,dest=dist/ .

## Export dist/windows/ (ferroshot-gui.exe, ferroshot.exe) cross-built with mingw-w64
build-windows:
	$(DOCKER) buildx build --target windows-artifact -f $(DOCKERFILE) --output type=local,dest=dist/ .

## Native macOS build into dist/macos/ (Mac host only, no container)
build-osx:
	@if [ "$$(uname -s)" != Darwin ]; then echo "build-osx needs a macOS host (Apple SDK cannot run in a Linux container)" >&2; exit 1; fi
	$(CARGO) build --release --workspace
	mkdir -p dist/macos
	cp target/release/ferroshot-gui target/release/ferroshot dist/macos/

##@ Maintenance

## cargo clean and remove dist/
clean:
	$(CARGO) clean
	rm -rf dist
