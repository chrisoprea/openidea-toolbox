# Linux build/test environment for the Tauri backend (same system packages as CI).
#   docker build -t toolbox-linux -f docker/linux-check.Dockerfile docker
#   docker run --rm -v "$PWD:/src" -v toolbox-target:/target -v toolbox-cargo:/usr/local/cargo/registry toolbox-linux
FROM rust:1-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends \
      libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev patchelf \
    && rm -rf /var/lib/apt/lists/* \
    && rustup component add clippy rustfmt
ENV CARGO_TARGET_DIR=/target CARGO_TERM_COLOR=always
WORKDIR /src/src-tauri
# tauri-build checks that frontendDist exists.
CMD ["bash", "-c", "mkdir -p ../dist && cargo clippy --all-targets -- -D warnings && cargo test"]
