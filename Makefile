.PHONY: build release install test fmt fmt-check lint check clean

build:
	cargo build

release:
	cargo build --release

install:
	cargo install --path . --locked

test:
	cargo test

fmt:
	cargo fmt

fmt-check:
	cargo fmt --check

lint:
	cargo clippy --all-targets -- -D warnings

check: fmt-check lint test

clean:
	cargo clean
