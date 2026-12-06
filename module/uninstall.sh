#!/system/bin/sh
# Clean up boot.d hook when droidfacker is uninstalled (user config & rules in /data/adb/droidfacker are preserved).
/system/bin/rm -f /data/adb/susfs_guard_lkm_avd/boot.d/50-droidfacker.sh 2>/dev/null
exit 0
