#!/system/bin/sh
SKIPUNZIP=0

DATA_DIR=/data/adb/droidfacker
PROFILES_DIR="$DATA_DIR/profiles"
RUNTIME_DIR="$DATA_DIR/runtime"

ui_print "- Installing droidfacker (arm64-v8a + x86_64, 16 KB aligned)"

# Use Android toybox mkdir explicitly: BusyBox mkdir -p can fail with EINVAL on '/' when SUSFS is loaded.
/system/bin/mkdir -p "$PROFILES_DIR" "$RUNTIME_DIR"
/system/bin/chmod 0755 "$MODPATH/bin/arm64-v8a/droidfackerd" "$MODPATH/bin/x86_64/droidfackerd" 2>/dev/null
/system/bin/chmod 0755 "$MODPATH/post-fs-data.sh" "$MODPATH/service.sh"

# Refresh bundled reference profiles
/system/bin/cp -f "$MODPATH/profiles/"*.toml "$PROFILES_DIR/" 2>/dev/null

# Install default config only if user does not already have one
if [ ! -f "$DATA_DIR/config.toml" ]; then
  /system/bin/cp -f "$MODPATH/config.toml" "$DATA_DIR/config.toml"
  ui_print "- Created default config at $DATA_DIR/config.toml"
else
  ui_print "- Preserved existing $DATA_DIR/config.toml"
fi

# Verify matching architecture binary
ARCH=$(uname -m)
case "$ARCH" in
  aarch64|arm64) BIN="$MODPATH/bin/arm64-v8a/droidfackerd" ;;
  x86_64)        BIN="$MODPATH/bin/x86_64/droidfackerd" ;;
  *) abort "! Unsupported kernel architecture: $ARCH" ;;
esac

if [ ! -x "$BIN" ]; then
  abort "! Missing droidfackerd binary for $ARCH ($BIN)"
fi

ui_print "- Verified binary for $ARCH: $($BIN --version 2>/dev/null || echo ok)"
ui_print "- Reboot to activate droidfacker in post-fs-data"
