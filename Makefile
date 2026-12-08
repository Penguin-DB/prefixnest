.PHONY: build release install docs completions man test fmt fmt-check lint check clean

build:
	cargo build

release:
	cargo build --release

install:
	cargo install --path . --locked

docs: completions man

completions:
	mkdir -p target/completions
	@for shell in bash elvish fish powershell zsh; do \
		cargo run --quiet -- generate completions $$shell > target/completions/prefixnest.$$shell || exit; \
	done

man:
	mkdir -p target/man
	cargo run --quiet -- generate man > target/man/prefixnest.1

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
