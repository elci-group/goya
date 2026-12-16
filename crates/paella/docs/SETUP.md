# Setting up the PS4 toolchain for Paella

Paella builds packages only with an **admitted** toolchain. Admission means
the following checks all pass:

- every pinned file matches `pins/openorbis-v0.5.4.toml`;
- clang and ld.lld report major version 18;
- PkgTool, create-gp4 and readoelf answer as expected;
- a real probe program is compiled, linked, converted, packaged and read back.

## Host

Linux x86-64 (developed on Pop!_OS 24.04, Ubuntu 24.04 base). You need:
- `sha256sum`, `tar`, `dpkg-deb` and `curl` (or the files placed by hand);
- 1 GiB free disk;
- g++ for the host tests.

## One command

```
apt install clang-18                      # or set CLANG and CLANGXX
crates/paella/scripts/setup-ps4-toolchain.sh [PREFIX]   # PREFIX defaults to ~/.local
paella doctor --target ps4 --json
```

The script needs no root. It writes `~/.config/paella/toolchain-ps4.toml`.
Pass `--toolchain-profile FILE` or set `PAELLA_TOOLCHAIN_PROFILE` to use
another profile. `OO_PS4_TOOLCHAIN` alone is never trusted: it is reported,
not used.

**Offline:** put the three files below into `PREFIX/share/paella-dl` first.
The script then only verifies them.

## What it installs, and why

| Component | Source | SHA-256 |
|---|---|---|
| OpenOrbis PS4 Toolchain v0.5.4 `toolchain-llvm-18.tar.gz` | github.com/OpenOrbis/OpenOrbis-PS4-Toolchain releases | `3c7cd5bb593ca74fa1c13fd59f3938dc0fc07985167f7275063019e63abe4526` (equals GitHub's published asset digest) |
| `libssl1.1_1.1.1f-1ubuntu2.24_amd64.deb` | Ubuntu focal-updates (InRelease signature checked with `ubuntu-archive-keyring`, hash present in its Packages index) | `7cf39d70a639017d1dd7c8d36daa2258063608688e449fddf40ffdd46f992a78` |
| `lld-18_1:18.1.3-1ubuntu1_amd64.deb` (only when no `ld.lld-18` is installed) | Ubuntu noble, `apt-get download` | `c574594d714bf445f4c2323fa99374c05b79be09a3899edbf9d4b7265c9ccc57` |

**Why libssl1.1:** PkgTool.Core is a self-contained .NET Core 3.0 binary.
It cannot load OpenSSL 3, and without OpenSSL 1.1 `pkg_build` aborts with
"No usable version of libssl". Paella passes the 1.1 library to PkgTool
alone, through `LD_LIBRARY_PATH`. It also passes
`DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1`, because there is no ICU.

**Licences:**
- The OpenOrbis toolchain and its stub modules (`libc.prx`, `libSceFios2.prx`, `right.sprx`, all marked `OPENORBIS-HOMEBREW`) are GPL-3.0.
- SDL2 is zlib.
- Fixture glyphs are rasterised from DejaVu Sans: Bitstream Vera licence, DejaVu changes public domain.

Each build's `dependency-lock.json` lists what it packaged. No Sony SDK,
keys or proprietary modules are used.

## Reproducibility

- The fingerprint covers file contents and tool versions, not install paths.
  Two independent installs on this host gave the same fingerprint,
  `fbffe3d48628edf93eb4b014281572d6349345c096a7931b12dd3dfae8e9b889`.
- With `SOURCE_DATE_EPOCH` set, packages are byte-identical across clean
  builds and across both installs. Three things make that true:
  - `volume_ts` in the GP4 is pinned to `SOURCE_DATE_EPOCH`;
  - object and debug paths are mapped (`-ffile-prefix-map`);
  - create-fself is given relative paths, because it records its `-in` path in the SELF.
- Without `SOURCE_DATE_EPOCH`, `volume_ts` is the build time. The report
  records this, and those packages differ only in time-derived fields.

Hashes from 16 December 2026 (`SOURCE_DATE_EPOCH=1797465600`):

| Package | Profile | SHA-256 | Bytes |
|---|---|---|---|
| PAELLA-CONTROL-01.00.pkg | debug | `64451cfcd75122d473e0eba7bf37088c217ad9bf205728bc03f716a87ea37cde` | 6619136 |
| PAELLA-CONTROL-01.00.pkg | release | `f487658de1cad3df5ab8e25a065f382cd11de49948fdb969f197aad999cba74d` | 6619136 |
| PAELLA-MINIMAL-01.00.pkg | debug | `8459aedd23a4fda088ba039ca4bd8c6f0024334c28dfb9b7595502512e0427c0` | 12976128 |
| PAELLA-MINIMAL-01.00.pkg | release | `2108b12d992c77ef042df1466c6bb9ad94983da99bff213a6611c402901cf3a1` | 12910592 |

## Removing a test package from a console

These are standard fake packages. Remove only `PAEL00001` or `PAEL00002`
through the console's own application deletion. Pollo keeps no save data:
it writes nothing to the console's storage.
