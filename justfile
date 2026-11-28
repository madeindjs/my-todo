# Development tasks. Install `just` (https://just.systems) or run the commands by hand.

# Run the Rust server and the Vite dev server (proxying /api and /mcp to Rust).
dev:
    (cd web && npm run dev) & cargo run -- serve; wait

# Build the frontend, then the single release binary embedding it.
build:
    cd web && npm ci && npm run build
    cargo build --release
    ls -lh target/release/my-todo

# Run all tests (frontend first: Rust tests need web/dist to exist).
test:
    cd web && npm test && npm run build
    cargo test

# Formatting and lints.
lint:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cd web && npm run typecheck
