# Builds, tests and packages XTStack for the processor of this image. Ubuntu 22.04 keeps the packages usable from glibc 2.35.
# Built by scripts/linux-docker.sh from the root of the repository.
FROM ubuntu:22.04
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl git gnupg unzip file zstd squashfs-tools build-essential binutils pkg-config \
      libvulkan-dev libx11-dev libxext-dev libxrandr-dev libxi-dev libxcursor-dev libxkbcommon-dev libxkbcommon-x11-dev \
      libwayland-dev wayland-protocols libxcb1-dev libfontconfig-dev libfreetype-dev libharfbuzz-dev libdbus-1-dev \
      mesa-vulkan-drivers xvfb dbus gnome-keyring desktop-file-utils \
 && curl -fsSL https://apt.llvm.org/llvm-snapshot.gpg.key | gpg --dearmor -o /usr/share/keyrings/llvm.gpg \
 && echo "deb [signed-by=/usr/share/keyrings/llvm.gpg] https://apt.llvm.org/jammy/ llvm-toolchain-jammy-19 main" > /etc/apt/sources.list.d/llvm.list \
 && apt-get update && apt-get install -y --no-install-recommends clang-19 lld-19 llvm-19 \
 && ln -s /usr/bin/clang-19 /usr/local/bin/clang && ln -s /usr/bin/ld.lld-19 /usr/local/bin/ld.lld \
 && rm -rf /var/lib/apt/lists/*

# The window draws with wgpu-native. Only its static library stays, so the program needs no library of ours.
RUN set -e; v=29.0.1.1; arch=$(uname -m); \
    case $arch in \
      x86_64) sum=95a4d90c071005a98d03eab348beaa6b07e16eb00d1dcdb9f8348f75eb97ec5a;; \
      aarch64) sum=015fcdf1dbae82e614a783cc38017e5399ae0927a889fe9b69c9b664bc61b47a;; \
    esac; \
    curl -fsSL -o /tmp/wgpu.zip "https://github.com/gfx-rs/wgpu-native/releases/download/v$v/wgpu-linux-$arch-release.zip"; \
    echo "$sum  /tmp/wgpu.zip" | sha256sum -c -; mkdir -p /opt/wgpu/bin; unzip -q /tmp/wgpu.zip -d /opt/wgpu; rm -f /tmp/wgpu.zip /opt/wgpu/lib/*.so; \
    printf '#!/bin/sh\nexec clang-19 -DUI_LINUX_HAS_WGPU=1 -I/opt/wgpu/include -L/opt/wgpu/lib "$@"\n' > /opt/wgpu/bin/clang-with-wgpu; \
    chmod +x /opt/wgpu/bin/clang-with-wgpu

RUN set -e; arch=$(uname -m); deb=$(dpkg --print-architecture); \
    curl -fsSL -o /tmp/nfpm.deb "https://github.com/goreleaser/nfpm/releases/download/v2.43.0/nfpm_2.43.0_$deb.deb"; dpkg -i /tmp/nfpm.deb; rm /tmp/nfpm.deb; \
    curl -fsSL -o /usr/local/bin/appimagetool "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$arch.AppImage"; chmod +x /usr/local/bin/appimagetool; \
    mkdir -p /opt/appimage; curl -fsSL -o "/opt/appimage/runtime-$arch" "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-$arch"

COPY workspace.blood /tmp/blood/workspace.blood
COPY scripts/install-blood.sh /tmp/blood/scripts/install-blood.sh
RUN ln -s "$(bash /tmp/blood/scripts/install-blood.sh /opt/blood)" /opt/blood-bin && rm -r /tmp/blood

# One test checks a folder that cannot be cleared: root can clear it, so the work is done by another user.
RUN useradd --create-home build && mkdir -p /home/build/.cache /dist && chown build /home/build/.cache /dist
ENV PATH=/opt/blood-bin:$PATH BLOOD_CC=/opt/wgpu/bin/clang-with-wgpu BLOOD_CPU=generic
USER build
WORKDIR /home/build/src
