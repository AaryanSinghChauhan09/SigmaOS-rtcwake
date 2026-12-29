// SPDX-License-Identifier: GPL-3.0-or-later
use sigmaos_rtcwake as rw;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_sigmaos-rtcwake"))
}

#[test]
fn list_modes_matches_sysfs() {
    let out = bin().arg("--list-modes").output().unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    // Sysfs power states are host-dependent ("freeze mem" vs
    // "freeze mem disk"); assert the static RTC mode tail instead.
    assert!(s.contains("off no on disable show"), "{}", s);
}

#[test]
fn missing_wake_time() {
    let out = bin().output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "sigmaos-rtcwake: must provide wake time (see --seconds, --time and --date options)\n"
    );
}

#[test]
fn bad_mode() {
    let out = bin().args(["-m", "bogus"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unrecognized suspend state 'bogus'"));
}

#[test]
fn exclusive_options() {
    let out = bin().args(["-a", "-l"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr)
        .contains("mutually exclusive arguments: --auto --local --utc"));
    let out = bin().args(["-s", "60", "-t", "100"]).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stderr)
        .contains("mutually exclusive arguments: --seconds --time --date"));
}

#[test]
fn invalid_seconds() {
    let out = bin().args(["-s", "x"]).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("invalid seconds argument: 'x'"));
}

#[test]
fn invalid_date() {
    let out = bin()
        .args(["--date", "not-a-date", "-m", "show"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("invalid time value \"not-a-date\""));
}

#[test]
fn rtc_permission_denied() {
    // Non-root: /dev/rtc0 open fails -> EPERM path.
    let out = bin().args(["-s", "60", "-m", "no"]).output().unwrap();
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("unable to find device"), "{}", e);
}

#[test]
fn bad_device() {
    let out = bin().args(["-d", "bogus", "-m", "show"]).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stderr).contains("/dev/bogus: unable to find device"));
}

#[test]
fn parse_sec_units() {
    // parse_sec is private; exercise via ul_parse_timestamp relative forms.
    assert!(rw::ul_parse_timestamp(b"+5min").is_ok());
    assert!(rw::ul_parse_timestamp(b"-5sec").is_ok());
    assert!(rw::ul_parse_timestamp(b"5").is_err()); // bare number: no suffix
    assert!(rw::ul_parse_timestamp(b"now").is_ok());
    assert!(rw::ul_parse_timestamp(b"garbage").is_err());
}
