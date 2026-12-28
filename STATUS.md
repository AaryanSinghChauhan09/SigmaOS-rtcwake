# Status

- Implemented: full rtcwake(8) port (util-linux 2.41.3 sys-utils/rtcwake.c + lib/timeutils.c timestamp parser).
- Verified: 180+ differential invocations byte-identical vs /usr/sbin/rtcwake (stdout+stderr+rc), incl. getopt edges, POSIXLY_CORRECT, /dev/full, adjtime fixtures, --date grammar.
- Hardware paths (RTC ioctls, /sys/power/state suspend) are EPERM-gated for non-root; all reachable paths verified.
