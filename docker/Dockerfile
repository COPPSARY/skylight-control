# Builds and tests Skylight Control for Linux on any computer that runs Docker:
#   node scripts/linux.mjs
# There are no real fans, keyboards or graphics cards in here. Hardware is
# played back with umockdev, and pictures are drawn on a virtual screen.
FROM ubuntu:22.04
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential ca-certificates curl pkg-config \
      libudev-dev libgl1-mesa-dri libgl1 libegl1 libxkbcommon0 \
      umockdev dbus xvfb xauth x11-utils imagemagick \
    && rm -rf /var/lib/apt/lists/*
RUN useradd -m dev && mkdir /target && chown dev /target
USER dev
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal -c clippy \
    && mkdir -p /home/dev/.cargo/registry
ENV PATH=/home/dev/.cargo/bin:$PATH CARGO_TARGET_DIR=/target
WORKDIR /src
