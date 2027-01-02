# SigmaOS-rtcwake

rtcwake(8)-compatible RTC alarm wake-from-suspend tool (util-linux port)

**Status:** implemented · GPL-3.0-or-later

## Component Contract

- **Provides:** `sigmaos-rtcwake`
- **Depends on:** none declared

## Overview

`rtcwake(8)`-compatible RTC alarm wake-from-suspend tool — a faithful Rust
port of util-linux 2.41.3 `sys-utils/rtcwake.c`.

## Features

- Suspend modes: `off`, `no`, `on`, `disable`, `show`, plus any state from
  `/sys/power/state` (e.g. `freeze`, `mem`).
- Wake time via `--seconds`/`-s`, `--time`/`-t` (epoch), or `--date`
  (full `ul_parse_timestamp` syntax: `now`, `today`, `@epoch`, `+5min`,
  `-1h`, `N ago`, weekday names, `strptime` formats).
- RTC device selection (`-d`/`--device`), clock mode (`-a`/`-l`/`-u`,
  `/etc/adjtime` third line), verbose (`-v`), dry-run (`-n`).
- Mutual-exclusion groups `{--auto,--local,--utc}` and
  `{--seconds,--time,--date}` matching `err_exclusive_options`.
- RTC wakealarm ioctls (`RTC_WKALM_SET`/`RD`), `/sys/power/state`
  suspend write, `oom_score_adj` protection, shutdown/poweroff exec for
  `-m off`.

## Usage

```sh
sigmaos-rtcwake -m mem -s 60     # suspend 'mem' for 60 seconds
sigmaos-rtcwake --list-modes     # list suspend modes
sigmaos-rtcwake -m show          # print current RTC alarm
```

## Verification

Differential-tested against util-linux 2.41.3 `rtcwake`: 180+
invocations byte-identical (stdout, stderr, exit code), including
getopt_long edge cases, `POSIXLY_CORRECT`, `/dev/full` write errors,
adjtime fixtures, and the full `--date` timestamp grammar.

## See Also

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-rtcwake)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
