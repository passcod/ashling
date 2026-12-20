# List available tasks
default:
    @just --list

# Build the workspace
build *args:
    cargo build --workspace {{ args }}

# Format the code
fmt:
    cargo fmt --all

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

# Run every check CI runs
check: lint test specs
