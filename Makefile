.PHONY: bootstrap build check dev-api dev-web docs-check test

bootstrap:
	npm ci --prefix web
	mkdir -p data

build:
	cargo build --workspace
	npm run build --prefix web

check:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace
	npm audit --prefix web --audit-level=high
	npm run lint --prefix web
	npm run typecheck --prefix web
	npm run test --prefix web
	npm run build --prefix web
	$(MAKE) docs-check

docs-check:
	npm ci --prefix docs --ignore-scripts
	npm run check --prefix docs
	PANEL_INTERNAL_TOKEN=validation-only docker compose config --quiet

dev-api:
	PANEL_INTERNAL_TOKEN=development-only-change-me \
	PANEL_COOKIE_SECURE=false \
	PANEL_BOOTSTRAP_WORKER_ID=018f3000-0000-7000-8000-000000000001 \
	cargo run -p panel-api

dev-web:
	npm run dev --prefix web

test:
	cargo test --workspace
	npm run test --prefix web
