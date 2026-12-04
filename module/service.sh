#!/system/bin/sh
# Runs late in boot after zygote and system_server are up.
MODDIR=${0%/*}
DATA_DIR=/data/adb/droidfacker
RUNTIME_DIR="$DATA_DIR/runtime"

[ -f "$MODDIR/disable" ] && exit 0
[ -f "$MODDIR/remove" ] && exit 0
[ "$(getprop persist.sys.safemode)" = 1 ] && exit 0
[ "$(getprop ro.sys.safemode)" = 1 ] && exit 0

ARCH=$(uname -m)
case "$ARCH" in
  aarch64|arm64) BIN="$MODDIR/bin/arm64-v8a/droidfackerd" ;;
  x86_64)        BIN="$MODDIR/bin/x86_64/droidfackerd" ;;
  *) exit 1 ;;
esac

[ -x "$BIN" ] || exit 1

# Wait for sys.boot_completed=1 (up to 60s)
i=0
while [ "$(getprop sys.boot_completed)" != "1" ] && [ "$i" -lt 60 ]; do
  sleep 1
  i=$((i + 1))
done

/system/bin/mkdir -p "$RUNTIME_DIR"
LOG="$MODDIR/service.log"
"$BIN" apply-late --config "$DATA_DIR/config.toml" --json >"$LOG" 2>&1
/system/bin/cp -f "$LOG" "$RUNTIME_DIR/service.log" 2>/dev/null
exit 0
