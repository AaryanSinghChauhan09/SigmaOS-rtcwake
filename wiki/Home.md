# SigmaOS-rtcwake

rtcwake(8)-compatible RTC alarm wake-from-suspend tool: suspend modes (off/no/on/disable/show + /sys/power/state states), --seconds/--time/--date wake times, RTC wakealarm ioctls, adjtime clock modes (util-linux rtcwake port)

## Overview

`SigmaOS-rtcwake` — rtcwake(8)-compatible RTC alarm wake-from-suspend tool: suspend modes (off/no/on/disable/show + /sys/power/state states), --seconds/--time/--date wake times, RTC wakealarm ioctls, adjtime clock modes (util-linux rtcwake port). It follows the fleet-wide
engineering principles: single responsibility, fail-fast errors, secure
defaults, AAA-tested code, and SigmaOS identity only.

## Component Contract

See `COMPONENT.toml` for the machine-readable contract (`provides`,
`depends_on`, maturity). See `AGENTS.md` for agent/contributor rules.

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector and registry
