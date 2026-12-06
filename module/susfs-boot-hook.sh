#!/system/bin/sh
# Installed to /data/adb/susfs_guard_lkm_avd/boot.d/50-droidfacker.sh
# Runs right after susfs_guard_lkm loads (SUSFS_STAGE: post-fs-data | service | now).
MODDIR=/data/adb/modules/droidfacker
DATA_DIR=/data/adb/droidfacker
RULES_FILE="$DATA_DIR/susfs.rules"

[ -d "$MODDIR" ] || exit 0
[ -f "$MODDIR/disable" ] && exit 0
[ -f "$MODDIR/remove" ] && exit 0
[ "$(getprop persist.sys.safemode)" = 1 ] && exit 0
[ "$(getprop ro.sys.safemode)" = 1 ] && exit 0
[ -f "$RULES_FILE" ] || exit 0

ARCH=$(uname -m)
case "$ARCH" in
  aarch64|arm64) BIN="$MODDIR/bin/arm64-v8a/droidfackerd" ;;
  x86_64)        BIN="$MODDIR/bin/x86_64/droidfackerd" ;;
  *) exit 0 ;;
esac

[ -x "$BIN" ] || exit 0
STAGE="${SUSFS_STAGE:-boot}"
exec "$BIN" susfs apply --stage "$STAGE"
