#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
echo "==> menjalankan $(basename "$0") dari $(pwd)"

# VMware Workstation keeps a private GTK stack under /usr/lib/vmware. The
# linuxdeploy gtk plugin searches /usr/lib recursively, picks up VMware's
# libgdk_pixbuf (and friends) and aborts because that copy needs libcroco,
# which is not installed. Filter those paths out of the bundler's `find`.
workdir="$(mktemp -d)"
trap 'rm -rf "$workdir"' EXIT

real_find="$(command -v find)"
cat > "$workdir/find" <<PY
#!/usr/bin/env python3
import subprocess, sys

proc = subprocess.Popen(["$real_find", *sys.argv[1:]], stdout=subprocess.PIPE)
data = proc.stdout.read()
if b"\\0" in data:
    parts = [p for p in data.split(b"\\0") if p and b"/vmware/" not in p]
    sys.stdout.buffer.write(b"\\0".join(parts))
    if data.endswith(b"\\0"):
        sys.stdout.buffer.write(b"\\0")
else:
    parts = [p for p in data.split(b"\\n") if b"/vmware/" not in p]
    sys.stdout.buffer.write(b"\\n".join(parts))
    if data.endswith(b"\\n"):
        sys.stdout.buffer.write(b"\\n")
sys.exit(proc.returncode)
PY
chmod +x "$workdir/find"

# VMware also exports /usr/lib/vmware/lib on LD_LIBRARY_PATH; keep the bundler
# on the system libraries.
unset LD_LIBRARY_PATH || true
export LD_LIBRARY_PATH=""

# Android signing helpers export SIGN=<keystore dir>. linuxdeploy's AppImage
# plugin reads SIGN as a GPG key id and aborts when it cannot find one.
unset SIGN

# CI runners and containers usually have no FUSE; the bundled tools are
# AppImages themselves and must run in extract-and-run mode there.
export APPIMAGE_EXTRACT_AND_RUN="${APPIMAGE_EXTRACT_AND_RUN:-1}"

export PATH="$workdir:$PATH"

npm run tauri -- build --bundles appimage "$@"

bundle_dir="src-tauri/target/release/bundle/appimage"
if compgen -G "$bundle_dir/*.AppImage" > /dev/null; then
    echo
    echo "==> AppImage selesai (versi dari src-tauri/tauri.conf.json):"
    ls -lh "$bundle_dir"/*.AppImage | awk '{ print "    " $5 "\t" $9 }'
fi
