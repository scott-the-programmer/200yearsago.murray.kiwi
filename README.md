# 200yearsago.murray.kiwi

A daily edition assembled from newspapers published on the same calendar date 200 years ago. The cutoff is midnight in Auckland.

## Fetch editions manually

In Codex, invoke `$200yearsago-fetch 7` to prepare, review and publish seven consecutive editions starting today. The [skill](.agents/skills/200yearsago-fetch/SKILL.md) is manual only. No cron job or background importer runs. For a fresh checkout, open this repository in Codex to discover its skill.

The Rust CLI can also prepare and check a batch without publishing. It requires Rust and curl. The optional start date is a **modern** ISO calendar date. Keep the directory outside the checkout.

```sh
stage=$(mktemp -d)
start=$(TZ=Pacific/Auckland date +%F)
cargo run --locked -p indexer -- fetch 7 "$stage" "$start"
cargo run --locked -p indexer -- check 7 "$stage" "$start"
```

The importer selects up to eight stories from distinct countries and papers where possible. It checks publication dates, skips existing files, and reports missing days. An individual archive failure is logged and other sources can still supply the edition. The initial archive downloads can exceed 1 GB. Temporary downloads are discarded when the command exits. Set `PAPER_CACHE` to an external directory to reuse downloads between runs.

Review each file before upload. OCR can corrupt names and merge columns. Headlines are editorial. Preserve attribution when translating or correcting extracts. Use the original publication date for the file name and `date` field. A list of sources and licences is in the reader under **About this paper**.

## Runtime

- `server/` is an Axum API and static file server. `GET /api/today` reads only the matching dated JSON file in `PAPER_DATA`. The response includes the time to next Auckland midnight. No query parameter selects an arbitrary date. Missing dates yield an empty list. Invalid files return HTTP 503.
- `frontend/` is the Rust WebAssembly reader. The browser loads the current issue, opens stories and stores bookmarks locally. The small JavaScript loader starts WebAssembly. `public/` holds the page shell, illustrations, styles and licensed fonts.
- `paper/` defines the shared issue schema. `indexer/` runs on the operator’s machine. Neither it nor its source archives are shipped to the Pi.

## Local development

Use Rust 1.98 or newer and the wasm-bindgen CLI version pinned by the frontend. After preparing a local stage:

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked wasm-bindgen-cli --version 0.2.127
cargo build --locked -p frontend --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir public/pkg target/wasm32-unknown-unknown/debug/frontend.wasm
PAPER_DATA="$stage" cargo run --locked -p server
```

Open http://127.0.0.1:8200. For container testing, mount a directory readable by UID 65534. The bundled installer creates readable files and never replaces an existing issue.

```sh
runtime=$(mktemp -d)
sh .agents/skills/200yearsago-fetch/scripts/install.sh "$stage" "$runtime/data"
docker build -t newspaper:test .
docker run --rm -p 127.0.0.1:8200:8200 -v "$runtime/data:/data:ro" newspaper:test
```

## Pi deployment

The GitHub workflow tests the Rust workspace and publishes multi-architecture GHCR images on pushes to main. The deployment uses the existing `smkiwi_default` Docker network and Watchtower. The Pi owns all published editions in `~/200yearsago/data/`. Back up that directory separately. The web container mounts it read-only. Recreating the container or updating the image leaves editions untouched.

On the Pi, place `docker-compose.yml` in `~/200yearsago` and run:

```sh
cd ~/200yearsago
mkdir -p data
docker compose pull
docker compose up -d
curl -fsS http://127.0.0.1:8200/healthz
```

The existing Cloudflare Tunnel should route `200yearsago.murray.kiwi` to `http://newspaper:8200`. Leave `/api/today` uncached. Verify both the homepage and the current edition over HTTPS. For rollback pin a data-free image by its full `sha-<commit>` tag and run Compose again.

## Checks

```sh
cargo fmt --all --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked -p frontend --target wasm32-unknown-unknown -- -D warnings
docker compose config --quiet
```
