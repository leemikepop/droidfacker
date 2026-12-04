#!/system/bin/sh
# Runs strictly before zygote starts so Java Build.*, native libc, raw mmap, and getprop agree.
MODDIR=${0%/*}
DATA_DIR=/data/adb/droidfacker
RUNTIME_DIR="$DATA_DIR/runtime"

[ -f "$MODDIR/disable" ] && exit 0
[ -f "$MODDIR/remove" ] && exit 0
[ "$(getprop persist.sys.safemode)" = 1 ] && exit 0
[ "$(getprop ro.sys.safemode)" = 1 ] && exit 0

mkdir -p "$RUNTIME_DIR"
umask 077

ARCH=$(uname -m)
case "$ARCH" in
  aarch64|arm64) BIN="$MODDIR/bin/arm64-v8a/droidfackerd" ;;
  x86_64)        BIN="$MODDIR/bin/x86_64/droidfackerd" ;;
  *) exit 1 ;;
esac

[ -x "$BIN" ] || exit 1

"$BIN" apply-boot --config "$DATA_DIR/config.toml" --json >"$RUNTIME_DIR/post-fs-data.log" 2>&1
rc=$?

if [ "$rc" = 0 ]; then
  desc="Active (post-fs-data OK, $ARCH)"
else
  desc="Error in post-fs-data (rc=$rc, see runtime/post-fs-data.log)"
fi
[ -f "$MODDIR/module.prop" ] && sed -i "s#^description=.*#description=$desc#" "$MODDIR/module.prop"
exit 0
