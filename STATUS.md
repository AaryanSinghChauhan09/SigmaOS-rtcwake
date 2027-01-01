# Status

- Implemented: full rtcwake(8) port (util-linux 2.41.3 sys-utils/rtcwake.c + lib/timeutils.c timestamp parser).
- Verified: 180+ differential invocations byte-identical vs /usr/sbin/rtcwake (stdout+stderr+rc), incl. getopt edges, POSIXLY_CORRECT, /dev/full, adjtime fixtures, --date grammar.
- Hardware paths (RTC ioctls, /sys/power/state suspend) are EPERM-gated for non-root; all reachable paths verified.

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `implemented`
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
