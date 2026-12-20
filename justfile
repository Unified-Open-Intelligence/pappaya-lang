default:
    @just --list

check:
    ci/steps.sh

gate:
    ci/gate.sh

fmt:
    cargo fmt --all

clippy:
    cargo clippy --workspace --all-targets --locked -- -D warnings

test:
    cargo test --workspace --locked --release --no-fail-fast

conformance:
    cargo run --locked --release -p pappaya-cli -- conformance conformance

english-cases:
    cargo run --locked -p pappaya-cases

agent-kit:
    cargo test --locked -p pappaya-cli --test agent_kit_writer

known-holes:
    cargo test --locked -p pappaya-cli --test known_holes_writer
