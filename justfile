# List available tasks
default:
    @just --list

# Build the workspace
build *args:
    cargo build --workspace {{ args }}

# Format the code
fmt: web-deps
    cargo fmt --all
    cd web && npm run --silent fmt

# Run clippy and check formatting
lint:
    cargo clippy --workspace --all-targets -- -D warnings
    cargo fmt --all --check

# Run the tests
test *args:
    cargo test --workspace --all-targets {{ args }}

# Check spec style and that code citations resolve
specs:
    .github/scripts/check-spec-style.sh
    .github/scripts/check-spec-citations.sh

# Build the WebAssembly bindings into web/src/pkg (profile: dev or release)
bindings profile="dev":
    #!/usr/bin/env bash
    set -euo pipefail
    want=$(awk '$0 == "name = \"wasm-bindgen\"" { getline; gsub(/version = |"/, ""); print; exit }' Cargo.lock)
    have=$(wasm-bindgen --version 2>/dev/null | cut -d' ' -f2 || true)
    if [ "$want" != "$have" ]; then
        echo "wasm-bindgen CLI is '${have:-missing}' but Cargo.lock has $want; run: cargo install wasm-bindgen-cli --version $want --locked" >&2
        exit 1
    fi
    cargo build -p ashling-wasm --target wasm32-unknown-unknown --profile {{ profile }}
    wasm-bindgen --target web --out-dir web/src/pkg \
        target/wasm32-unknown-unknown/{{ if profile == "dev" { "debug" } else { profile } }}/ashling_wasm.wasm

# Rebuild the bindings whenever the Rust changes (needs watchexec)
watch:
    watchexec --watch crates --exts rs,toml --restart -- just bindings

# Run the front end's dev server
dev: bindings web-deps
    cd web && npm run dev

# Build the front end for production
web-build: (bindings "release") web-deps
    cd web && npm run build

# Run the server, with the editor as last built by web-build
serve *args:
    cargo run -p ashling-server -- serve {{ args }}

# Gather what the server's container image holds into target/image, with the editor from web/dist
image-files:
    cargo build -p ashling-server --profile dist --locked
    rm -rf target/image
    mkdir -p target/image
    cp target/dist/ashling-server target/image/
    cp -r web/dist target/image/editor
    .github/scripts/fetch-copilot-runtime.sh target/image/copilot

# Lint, type-check and check formatting of the front end
web-lint: bindings web-deps
    cd web && npm run --silent lint
    cd web && npm run --silent typecheck
    cd web && npm run --silent fmt:check

[private]
web-deps:
    @[ -d web/node_modules ] || (cd web && npm ci)

# Run every check CI runs
check: lint test specs web-lint
