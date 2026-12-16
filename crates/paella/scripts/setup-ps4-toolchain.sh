#!/bin/sh
# Install Paella's pinned PS4 toolchain without root, then write the
# toolchain profile that `paella doctor --target ps4` admits.
#
#   setup-ps4-toolchain.sh [PREFIX]          PREFIX defaults to ~/.local
#
# What it fetches, each checked against the SHA-256 recorded here before use:
#   - OpenOrbis PS4 Toolchain v0.5.4, toolchain-llvm-18.tar.gz (GitHub release)
#   - libssl1.1 1.1.1f-1ubuntu2.24 (Ubuntu focal-updates), only for PkgTool.Core,
#     a .NET Core 3.0 single-file binary that cannot load OpenSSL 3
#   - lld-18 1:18.1.3-1ubuntu1 (Ubuntu noble) via `apt-get download`, only when
#     no ld.lld 18 is installed
# clang 18 must already be installed (apt install clang-18, or set CLANG and
# CLANGXX). Nothing is run from the downloads during setup; `paella doctor`
# pins every toolchain file and runs a full compile/link/convert/package/
# readback probe before any build uses them.
#
# Offline: put the three files in $PREFIX/share/paella-dl first; the script
# then only verifies them.
set -eu

PREFIX=${1:-"$HOME/.local"}
DL="$PREFIX/share/paella-dl"
OO_URL=https://github.com/OpenOrbis/OpenOrbis-PS4-Toolchain/releases/download/v0.5.4/toolchain-llvm-18.tar.gz
OO_SHA=3c7cd5bb593ca74fa1c13fd59f3938dc0fc07985167f7275063019e63abe4526
SSL_URL=http://archive.ubuntu.com/ubuntu/pool/main/o/openssl/libssl1.1_1.1.1f-1ubuntu2.24_amd64.deb
SSL_SHA=7cf39d70a639017d1dd7c8d36daa2258063608688e449fddf40ffdd46f992a78
LLD_DEB_SHA=c574594d714bf445f4c2323fa99374c05b79be09a3899edbf9d4b7265c9ccc57

die() { echo "setup-ps4-toolchain: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "missing host tool: $1"; }
fetch() { # url sha file
    if [ ! -f "$3" ]; then
        need curl
        curl -fsSL --proto '=https,http' -o "$3.part" "$1" || die "download failed: $1 (offline? place the file at $3)"
        mv "$3.part" "$3"
    fi
    got=$(sha256sum "$3" | cut -d' ' -f1)
    [ "$got" = "$2" ] || die "$3: sha256 $got, expected $2 (file removed? not deleting it; inspect it yourself)"
}

[ "$(uname -s)/$(uname -m)" = "Linux/x86_64" ] || die "host must be Linux x86_64"
need sha256sum; need tar; need dpkg-deb
mkdir -p "$DL"

# 1. OpenOrbis
fetch "$OO_URL" "$OO_SHA" "$DL/toolchain-llvm-18.tar.gz"
OO="$PREFIX/share/openorbis/v0.5.4"
if [ ! -f "$OO/OpenOrbis/PS4Toolchain/link.x" ]; then
    mkdir -p "$OO"
    tar -xzf "$DL/toolchain-llvm-18.tar.gz" -C "$OO" --no-same-owner
fi
ROOT="$OO/OpenOrbis/PS4Toolchain"
[ -f "$ROOT/link.x" ] || die "archive did not contain OpenOrbis/PS4Toolchain/link.x"

# 2. libssl1.1 for PkgTool.Core
fetch "$SSL_URL" "$SSL_SHA" "$DL/libssl1.1_1.1.1f-1ubuntu2.24_amd64.deb"
SSL="$PREFIX/opt/paella-openssl-1.1"
[ -f "$SSL/usr/lib/x86_64-linux-gnu/libssl.so.1.1" ] || { mkdir -p "$SSL" && dpkg-deb -x "$DL/libssl1.1_1.1.1f-1ubuntu2.24_amd64.deb" "$SSL"; }

# 3. clang 18
CLANG=${CLANG:-$(command -v clang-18 || true)}
CLANGXX=${CLANGXX:-$(command -v clang++-18 || true)}
[ -n "$CLANG" ] && [ -n "$CLANGXX" ] || die "clang 18 not found: apt install clang-18, or set CLANG and CLANGXX"

# 4. ld.lld 18
LLD=${LLD:-$(command -v ld.lld-18 || true)}
if [ -z "$LLD" ]; then
    deb="$DL/lld-18_18.1.3-1ubuntu1_amd64.deb"
    if [ ! -f "$deb" ]; then
        need apt-get
        (cd "$DL" && apt-get download lld-18=1:18.1.3-1ubuntu1) || die "apt-get download lld-18 failed (Ubuntu 24.04 archives needed, or install lld-18)"
        mv "$DL"/lld-18_1*18.1.3-1ubuntu1_amd64.deb "$deb"
    fi
    got=$(sha256sum "$deb" | cut -d' ' -f1)
    [ "$got" = "$LLD_DEB_SHA" ] || die "$deb: sha256 $got, expected $LLD_DEB_SHA"
    L="$PREFIX/opt/paella-lld-18"
    [ -x "$L/usr/lib/llvm-18/bin/lld" ] || { mkdir -p "$L" && dpkg-deb -x "$deb" "$L"; }
    # lld-18 links against libLLVM 18 from the clang installation.
    libllvm=$(ldd "$(readlink -f "$CLANG")" | sed -n 's/.*libLLVM.so.18.1 => \([^ ]*\).*/\1/p')
    if [ -n "$libllvm" ] && [ ! -e "$L/usr/lib/llvm-18/lib/libLLVM.so.18.1" ]; then
        mkdir -p "$L/usr/lib/llvm-18/lib" && ln -s "$libllvm" "$L/usr/lib/llvm-18/lib/libLLVM.so.18.1"
    fi
    LLD="$L/usr/lib/llvm-18/bin/ld.lld"
fi

# 5. Profile
CONF="${XDG_CONFIG_HOME:-$HOME/.config}/paella"
mkdir -p "$CONF"
cat > "$CONF/toolchain-ps4.toml" <<PROFILE
# Written by setup-ps4-toolchain.sh. paella doctor re-checks every pin.
schema = "paella-toolchain/1"
pins = "openorbis-v0.5.4"
openorbis_root = "$ROOT"
clang = "$CLANG"
clangxx = "$CLANGXX"
ld_lld = "$LLD"
openssl11_lib_dir = "$SSL/usr/lib/x86_64-linux-gnu"
PROFILE
echo "wrote $CONF/toolchain-ps4.toml"
echo "next: paella doctor --target ps4 --json"
