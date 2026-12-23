OUT ?= dist/gdcontext
PROJECT ?=

.PHONY: skill install-skill test check install clean

skill:
	./scripts/package-skill.sh "$(OUT)"

install-skill:
	@if [ -z "$(PROJECT)" ]; then echo "Usage: make install-skill PROJECT=/path/to/project"; exit 2; fi
	./scripts/install-skill.sh "$(PROJECT)"

test:
	cargo test

check:
	cargo clippy --all-targets

install:
	cargo install --path . --offline --force

clean:
	rm -rf dist target
