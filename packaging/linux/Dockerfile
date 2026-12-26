FROM rust:1.99.1-bookworm AS rust

FROM ubuntu:22.04
RUN apt-get update \
 && case "$(dpkg --print-architecture)" in arm64) other=x86-64;; *) other=aarch64;; esac \
 && apt-get install -y --no-install-recommends ca-certificates git build-essential binutils file python3 \
      gcc-$other-linux-gnu g++-$other-linux-gnu \
      mesa-vulkan-drivers libvulkan1 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libx11-6 libxcb1 libfontconfig1 \
      dbus gnome-keyring desktop-file-utils xvfb \
 && rm -rf /var/lib/apt/lists/*
COPY --from=rust /usr/local/rustup /usr/local/rustup
COPY --from=rust /usr/local/cargo /usr/local/cargo
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
RUN rustup target add x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu && rustup component add clippy rustfmt
ADD https://github.com/goreleaser/nfpm/releases/download/v2.43.0/nfpm_2.43.0_amd64.deb /tmp/nfpm_amd64.deb
ADD https://github.com/goreleaser/nfpm/releases/download/v2.43.0/nfpm_2.43.0_arm64.deb /tmp/nfpm_arm64.deb
ADD https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage /tmp/appimagetool-x86_64
ADD https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-aarch64.AppImage /tmp/appimagetool-aarch64
ADD https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64 /opt/appimage/runtime-x86_64
ADD https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-aarch64 /opt/appimage/runtime-aarch64
RUN dpkg -i /tmp/nfpm_$(dpkg --print-architecture).deb && install -m 755 /tmp/appimagetool-$(uname -m) /usr/local/bin/appimagetool && rm /tmp/nfpm_*.deb /tmp/appimagetool-*
RUN apt-get update && apt-get install -y --no-install-recommends file squashfs-tools zstd && rm -rf /var/lib/apt/lists/*
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CARGO_TARGET_DIR=/target
WORKDIR /src
