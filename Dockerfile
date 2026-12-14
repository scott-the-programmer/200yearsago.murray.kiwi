# syntax=docker/dockerfile:1
FROM --platform=$BUILDPLATFORM rust:1.98-trixie AS base
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY paper paper
COPY frontend frontend
COPY server server
COPY indexer/Cargo.toml indexer/
RUN mkdir -p indexer/src && touch indexer/src/main.rs

FROM base AS browser
RUN rustup target add wasm32-unknown-unknown && \
    case "$(uname -m)" in x86_64|aarch64) \
      file="wasm-bindgen-0.2.127-$(uname -m)-unknown-linux-musl.tar.gz"; \
      url="https://github.com/wasm-bindgen/wasm-bindgen/releases/download/0.2.127/$file"; \
      curl -fsSL --retry 3 "$url" -o "$file" && \
      curl -fsSL --retry 3 "$url.sha256sum" -o "$file.sha256sum" && sed "s|gh-release/||" "$file.sha256sum" | sha256sum -c - && \
      tar -xzf "$file" --strip-components=1 -C /usr/local/bin --wildcards "*/wasm-bindgen";; \
    esac
RUN cargo build --locked --release -p frontend --target wasm32-unknown-unknown && \
    wasm-bindgen --target web --no-typescript --out-dir /pkg target/wasm32-unknown-unknown/release/frontend.wasm

FROM base AS api
ARG TARGETARCH
RUN case "$TARGETARCH" in \
    amd64) target=x86_64-unknown-linux-gnu; compiler=x86_64-linux-gnu-gcc ;; \
    arm64) target=aarch64-unknown-linux-gnu; compiler=aarch64-linux-gnu-gcc ;; \
    arm) target=armv7-unknown-linux-gnueabihf; compiler=arm-linux-gnueabihf-gcc ;; \
    *) exit 1 ;; esac && \
    (command -v "$compiler" || (apt-get update && apt-get install -y --no-install-recommends "gcc-${compiler%-gcc}" "libc6-dev-$(case "$TARGETARCH" in arm) echo armhf;; *) echo "$TARGETARCH";; esac)-cross")) && \
    rustup target add "$target" && \
    RUSTFLAGS="-C linker=$compiler" cargo build --locked --release --target "$target" -p server && \
    cp "target/$target/release/server" /newspaper

FROM debian:trixie-slim
WORKDIR /app
COPY --from=api /newspaper /app/newspaper
COPY public public
COPY --from=browser /pkg public/pkg
ENV PAPER_BIND=0.0.0.0:8200 PAPER_DATA=/data
USER 65534:65534
EXPOSE 8200
ENTRYPOINT ["/app/newspaper"]
