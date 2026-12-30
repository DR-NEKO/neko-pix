#!/usr/bin/env bash
# Assemble an already built pair. Run as the developer, without sudo.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${ARM_ROOTFS:?Use an Ubuntu arm64 rootfs to verify the unpacked ARM binary}"
version=$(awk -F '"' '/^version = / {print $2;exit}' Cargo.toml)
[[ $version =~ ^[0-9]+[.][0-9]+[.][0-9]+$ ]]
mkdir -p build dist
stage=$(mktemp -d "$PWD/build/package-${version}.XXXXXX")
echo "Package tests in $stage"
for arch in amd64 arm64; do
    bin=target/release/neko-pix
    if [[ $arch == arm64 ]];then bin=${ARM_APP:-target/arm/aarch64-unknown-linux-gnu/release/neko-pix};fi
    file=$(scripts/package-deb.sh "$bin" "$stage")
    [[ $(dpkg-deb -f "$file" Version) == "$version" ]]
    [[ $(dpkg-deb -f "$file" Architecture) == "$arch" ]]
    dpkg-deb -f "$file" Package Version Architecture Depends
    dpkg-deb -x "$file" "$stage/$arch"
    installed="$stage/$arch/usr/bin/neko-pix"
    cmp "$bin" "$installed"
    for desktop in packaging/*.desktop;do
        cmp "$desktop" "$stage/$arch/usr/share/applications/${desktop##*/}"
        if command -v desktop-file-validate >/dev/null;then desktop-file-validate "$desktop";fi
    done
    if [[ $arch == amd64 ]];then
        [[ $("$installed" --version) == "neko-pix $version (x86_64)" ]]
    else
        [[ $(ARM_APP="$installed" tests/qemu-app.sh --version) == "neko-pix $version (aarch64)" ]]
    fi
    echo "Validated $arch executable and package"
done
name="neko-pix-$version"
tar --transform="s,^,$name/," --exclude='__pycache__' --exclude='*.pyc' \
    -czf "$stage/$name-src.tar.gz" Cargo.toml Cargo.lock rust-toolchain.toml .gitignore \
    build.rs src scripts tests docs assets packaging vendor README.md
tar -xzf "$stage/$name-src.tar.gz" -C "$stage"
diff -qr vendor "$stage/$name/vendor"
diff -qr src "$stage/$name/src"
cmp Cargo.lock "$stage/$name/Cargo.lock"
# Publish only after both binaries and the source archive passed verification.
mv "$stage"/*.deb "$stage/$name-src.tar.gz" dist/
(
    cd dist
    sha256sum neko-pix_"$version"_{amd64,arm64}.deb "$name-src.tar.gz" > "$name.sha256"
    sha256sum -c "$name.sha256"
    sha256sum *.deb >SHA256SUMS
    sha256sum *.tar.gz >SHA256SUMS.source
)
