#!/system/bin/sh
# Runs strictly before zygote starts so Java Build.*, native libc, raw mmap, and getprop agree.
MODDIR=${0%/*}
DATA_DIR=/data/adb/droidfacker
PROFILES_DIR="$DATA_DIR/profiles"
RUNTIME_DIR="$DATA_DIR/runtime"

[ -f "$MODDIR/disable" ] && exit 0
[ -f "$MODDIR/remove" ] && exit 0
[ "$(getprop persist.sys.safemode)" = 1 ] && exit 0
[ "$(getprop ro.sys.safemode)" = 1 ] && exit 0

# Use toybox mkdir/cp (BusyBox mkdir -p can fail under SUSFS) and self-heal data dir if needed.
/system/bin/mkdir -p "$PROFILES_DIR" "$RUNTIME_DIR"
[ -f "$DATA_DIR/config.toml" ] || /system/bin/cp -f "$MODDIR/config.toml" "$DATA_DIR/config.toml"
if ! ls "$PROFILES_DIR"/*.toml >/dev/null 2>&1; then
  /system/bin/cp -f "$MODDIR/profiles/"*.toml "$PROFILES_DIR/" 2>/dev/null
fi
umask 077

ARCH=$(uname -m)
case "$ARCH" in
  aarch64|arm64) BIN="$MODDIR/bin/arm64-v8a/droidfackerd" ;;
  x86_64)        BIN="$MODDIR/bin/x86_64/droidfackerd" ;;
  *) exit 1 ;;
esac

[ -x "$BIN" ] || exit 1

LOG="$MODDIR/post-fs-data.log"
"$BIN" apply-boot --config "$DATA_DIR/config.toml" --json >"$LOG" 2>&1
rc=$?
/system/bin/cp -f "$LOG" "$RUNTIME_DIR/post-fs-data.log" 2>/dev/null

if [ "$rc" = 0 ]; then
  desc="Active (post-fs-data OK, $ARCH)"
else
  desc="Error in post-fs-data (rc=$rc, see post-fs-data.log)"
fi
[ -f "$MODDIR/module.prop" ] && sed -i "s#^description=.*#description=$desc#" "$MODDIR/module.prop"
exit 0
