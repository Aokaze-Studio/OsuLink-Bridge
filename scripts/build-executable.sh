#!/usr/bin/env bash
#
# Build the Windows executable for OsuLink Bridge.
#
# Di Windows (Git Bash / MSYS2) script ini memanggil NSIS bawaan Tauri dan
# menghasilkan installer `*-setup.exe`. Di Linux/macOS script ini melakukan
# cross-compile ke `x86_64-pc-windows-msvc` memakai cargo-xwin sehingga
# menghasilkan `OsuLink Bridge.exe` tanpa installer (NSIS cross bisa dipakai
# kalau `makensis`, `llvm-rc` dan `lld` tersedia).
#
# Pemakaian:
#   ./scripts/build-executable.sh               # Windows: installer NSIS; Linux/macOS: .exe saja
#   ./scripts/build-executable.sh --installer   # paksa installer NSIS
#   ./scripts/build-executable.sh --no-bundle   # paksa hanya .exe (tanpa installer)
#   ./scripts/build-executable.sh --msi         # MSI (hanya bisa di Windows)
#   ./scripts/build-executable.sh --target aarch64-pc-windows-msvc
#   ./scripts/build-executable.sh --clean
#
set -euo pipefail

cd "$(dirname "$0")/.."

BUNDLE="auto" # auto | nsis | msi | none
TARGET="x86_64-pc-windows-msvc"
CLEAN=0

usage() {
    sed -n '3,20p' "$0" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --installer) BUNDLE="nsis" ;;
        --no-bundle | --exe-only) BUNDLE="none" ;;
        --msi) BUNDLE="msi" ;;
        --target) TARGET="${2:?--target butuh nilai triple}"; shift ;;
        --target=*) TARGET="${1#*=}" ;;
        --clean) CLEAN=1 ;;
        -h | --help) usage; exit 0 ;;
        *)
            echo "opsi tidak dikenal: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
    shift
done

host_raw="$(uname -s)"
case "$host_raw" in
    MINGW* | MSYS* | CYGWIN*) host_kind="windows" ;;
    Linux) host_kind="linux" ;;
    Darwin) host_kind="macos" ;;
    *)
        echo "host tidak didukung: $host_raw" >&2
        exit 1
        ;;
esac

require() {
    command -v "$1" >/dev/null 2>&1 || {
        echo "butuh '$1' tetapi tidak ditemukan di PATH." >&2
        exit 1
    }
}

require cargo
require npm

if [[ ! -d node_modules ]]; then
    echo "==> node_modules belum ada, menjalankan npm ci"
    npm ci
fi

if [[ "$CLEAN" == 1 ]]; then
    echo "==> membersihkan hasil build lama ($TARGET)"
    (cd src-tauri && cargo clean --target "$TARGET" >/dev/null 2>&1 || cargo clean >/dev/null 2>&1 || true)
fi

if [[ "$host_kind" == "windows" ]]; then
    case "$BUNDLE" in
        auto) bundles="nsis" ;;
        msi) bundles="msi" ;;
        none) bundles="" ;;
        *) bundles="$BUNDLE" ;;
    esac

    echo "==> Build Windows native (${bundles:-executable only})"
    if [[ -n "$bundles" ]]; then
        npm run tauri -- build --bundles "$bundles"
    else
        npm run tauri -- build --no-bundle
    fi
    out_dir="src-tauri/target/release"
else
    if [[ "$BUNDLE" == "msi" ]]; then
        echo "MSI (WiX) hanya bisa dibuat di Windows. Gunakan --installer atau --no-bundle." >&2
        exit 2
    fi

    require rustup
    if ! rustup target list --installed | grep -qx "$TARGET"; then
        echo "==> Menambahkan target Rust $TARGET"
        rustup target add "$TARGET"
    fi

    if ! cargo xwin --version >/dev/null 2>&1; then
        cat >&2 <<'MSG'
cargo-xwin belum terpasang. Install dulu:

    cargo install --locked cargo-xwin

Butuh juga linker LLVM: paket `llvm` dan `lld` (Ubuntu: `sudo apt install llvm lld`,
Fedora: `sudo dnf install llvm lld`).
MSG
        exit 1
    fi

    if [[ "$BUNDLE" == "auto" ]]; then
        # Installer cross-compile butuh NSIS + llvm-rc; kalau tidak lengkap,
        # cukup hasilkan .exe supaya build tidak menggantung.
        if command -v makensis >/dev/null 2>&1 && command -v llvm-rc >/dev/null 2>&1; then
            BUNDLE="nsis"
        else
            BUNDLE="none"
        fi
    fi

    if [[ "$BUNDLE" == "nsis" ]]; then
        require makensis
        require llvm-rc
        echo "==> Cross-compile $TARGET + installer NSIS"
        build_args=(--runner cargo-xwin --target "$TARGET" --bundles nsis)
    else
        echo "==> Cross-compile $TARGET (executable saja)"
        build_args=(--runner cargo-xwin --target "$TARGET" --no-bundle)
    fi

    # RUSTC_WRAPPER kosong mencegah sccache/rustc wrapper host dipakai saat
    # cross-compile.
    RUSTC_WRAPPER= npm run tauri -- build "${build_args[@]}"
    out_dir="src-tauri/target/$TARGET/release"
fi

echo
echo "==> Selesai. Artefak Windows:"
found=0
if [[ -d "$out_dir/bundle" ]]; then
    while IFS= read -r file; do
        echo "  $file"
        found=1
    done < <(find "$out_dir/bundle" -type f \( -name '*.exe' -o -name '*.msi' \) | sort)
fi
if [[ "$found" == 0 ]]; then
    while IFS= read -r file; do
        echo "  $file"
        found=1
    done < <(find "$out_dir" -maxdepth 1 -type f -name '*.exe' | sort)
fi
if [[ "$found" == 0 ]]; then
    echo "  (tidak ada .exe/.msi yang ditemukan di $out_dir)" >&2
    exit 1
fi
