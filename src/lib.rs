// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-rtcwake engine — a faithful port of util-linux 2.41.3
//! `sys-utils/rtcwake.c` plus the `lib/timeutils.c` timestamp
//! parser and `lib/strutils.c` number parsers it uses.
//!
//! `unsafe` is used for RTC/sysfs ioctls, libc strptime/mktime and
//! libc stdio — no safe-std equivalent exists.

#![allow(missing_docs)]

use std::ffi::{CStr, CString};
use std::sync::OnceLock;

// ------------------------------------------------------------------
// diagnostics
// ------------------------------------------------------------------

static PROG: OnceLock<String> = OnceLock::new();

/// Set the program name used in diagnostics.
pub fn set_prog(name: &str) {
    let _ = PROG.set(name.to_string());
}

fn prog() -> &'static str {
    PROG.get().map(String::as_str).unwrap_or("blkdiscard")
}

/// Write bytes to the real glibc `stdout` FILE.
pub fn stdout_write_bytes(b: &[u8]) {
    if b.is_empty() {
        return;
    }
    // SAFETY: stdout is a valid FILE*; fwrite on a plain buffer.
    unsafe {
        libc::fwrite(b.as_ptr() as *const libc::c_void, 1, b.len(), stdout);
    }
}

/// Write a string to stdout.
pub fn stdout_write(s: &str) {
    stdout_write_bytes(s.as_bytes());
}

extern "C" {
    /// The real glibc `stdout` global.
    static stdout: *mut libc::FILE;
}

/// Write bytes to stderr without panicking.
pub fn stderr_write_bytes(s: &[u8]) {
    use std::io::Write;
    let mut e = std::io::stderr().lock();
    let _ = e.write_all(s);
    let _ = e.flush();
}

/// Write a line to stderr without panicking.
pub fn stderr_write(s: &str) {
    stderr_write_bytes(s.as_bytes());
}

/// `warnx`: `<prog>: <msg>`.
pub fn warnx(msg: &str) {
    stderr_write(&format!("{}: {}\n", prog(), msg));
}

/// `warn`: `<prog>: <msg>: <strerror(errno)>`.
pub fn warn_errno(msg: &str, errno: i32) {
    stderr_write(&format!("{}: {}: {}\n", prog(), msg, errno_str(errno)));
}

/// `err`: `<prog>: <msg>: <strerror(errno)>` then exit `code`.
pub fn err_errno(code: i32, msg: &str, errno: i32) -> ! {
    warn_errno(msg, errno);
    std::process::exit(code);
}

/// `errx`: `<prog>: <msg>` then exit `code`.
pub fn errx(code: i32, msg: &str) -> ! {
    stderr_write(&format!("{}: {}\n", prog(), msg));
    std::process::exit(code);
}

/// `errtryhelp`: diagnostic + Try-line then exit `code`.
pub fn errtryhelp(code: i32, msg: &str) -> ! {
    stderr_write(&format!("{}: {}\n", prog(), msg));
    stderr_write(&format!("Try '{} --help' for more information.\n", prog()));
    std::process::exit(code);
}

/// `strerror(3)` text.
pub fn errno_str(e: i32) -> String {
    // SAFETY: strerror returns a pointer to a static/thread-local
    // buffer; contents are copied out immediately.
    unsafe {
        let p = libc::strerror(e);
        if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

pub fn errno_now() -> i32 {
    // SAFETY: thread-local errno.
    unsafe { *libc::__errno_location() }
}

/// Flush stdout; `Err(errno)` on pending write error (`close_stdout`).
pub fn flush_stdout() -> Result<(), i32> {
    // SAFETY: stdout is a valid FILE* for the process lifetime.
    unsafe {
        if libc::ferror(stdout) != 0 {
            return Err(errno_now());
        }
        libc::fflush(stdout);
        if libc::ferror(stdout) != 0 {
            return Err(errno_now());
        }
    }
    Ok(())
}

/// `close_stdout_atexit` behaviour.
pub fn close_stdout_or_exit(code: i32) -> ! {
    if let Err(e) = flush_stdout() {
        if e == 0 {
            errx(1, "write error");
        } else {
            err_errno(1, "write error", e);
        }
    }
    std::process::exit(code);
}

/// Set the thread-local `errno` (models C assignments).
pub fn set_errno(e: i32) {
    // SAFETY: thread-local errno.
    unsafe { *libc::__errno_location() = e };
}

/// Apply the locale from the environment.
pub fn init() {
    // SAFETY: setlocale is a plain libc call.
    unsafe {
        libc::setlocale(libc::LC_ALL, c"".as_ptr());
    }
}

// ------------------------------------------------------------------
// strutils: ul_strtos64 / str2num_or_err / strtotime_or_err
// ------------------------------------------------------------------

const STRTOXX_EXIT_CODE: i32 = 1;

/// `ul_strtos64` — strtoimax base `base`; errno/ERANGE/EINVAL modelled.
pub fn ul_strtos64(s: &[u8], base: i32) -> Result<i64, i32> {
    if s.is_empty() {
        set_errno(libc::EINVAL);
        return Err(libc::EINVAL);
    }
    let c = match CString::new(s) {
        Ok(c) => c,
        Err(_) => {
            set_errno(libc::EINVAL);
            return Err(libc::EINVAL);
        }
    };
    let mut end: *mut libc::c_char = std::ptr::null_mut();
    set_errno(0);
    // SAFETY: strtoimax on a NUL-terminated buffer.
    let v = unsafe { libc::strtoll(c.as_ptr(), &mut end, base) };
    let e = errno_now();
    if e != 0 {
        return Err(e);
    }
    unsafe {
        if std::ptr::eq(end, c.as_ptr()) || *end != 0 {
            set_errno(libc::EINVAL);
            return Err(libc::EINVAL);
        }
    }
    Ok(v)
}

/// `str2num_or_err(str, 10, errmesg, 0, 0)` = `strtos64_or_err`.
pub fn strtos64_or_err(s: &[u8], errmesg: &str) -> i64 {
    let shown = String::from_utf8_lossy(s);
    match ul_strtos64(s, 10) {
        Ok(v) => v,
        Err(_) => {
            let m = format!("{}: '{}'", errmesg, shown);
            if errno_now() == libc::ERANGE {
                err_errno(STRTOXX_EXIT_CODE, &m, libc::ERANGE);
            }
            errx(STRTOXX_EXIT_CODE, &m);
        }
    }
}

/// `strtotime_or_err` — (time_t) strtos64_or_err.
pub fn strtotime_or_err(s: &[u8], errmesg: &str) -> i64 {
    strtos64_or_err(s, errmesg)
}

// ------------------------------------------------------------------
// timeutils: parse_sec / parse_subseconds / parse_timestamp_reference
// ------------------------------------------------------------------

const USEC_PER_SEC: u64 = 1_000_000;
const USEC_PER_MINUTE: u64 = 60 * USEC_PER_SEC;
const USEC_PER_HOUR: u64 = 3600 * USEC_PER_SEC;
const USEC_PER_DAY: u64 = 24 * USEC_PER_HOUR;
const USEC_PER_WEEK: u64 = 7 * USEC_PER_DAY;
const USEC_PER_MONTH: u64 = 2629800 * USEC_PER_SEC;
const USEC_PER_YEAR: u64 = 31557600 * USEC_PER_SEC; // 365.25 days

const SEC_TABLE: &[(&str, u64)] = &[
    ("seconds", USEC_PER_SEC),
    ("second", USEC_PER_SEC),
    ("sec", USEC_PER_SEC),
    ("s", USEC_PER_SEC),
    ("minutes", USEC_PER_MINUTE),
    ("minute", USEC_PER_MINUTE),
    ("min", USEC_PER_MINUTE),
    ("months", USEC_PER_MONTH),
    ("month", USEC_PER_MONTH),
    ("msec", USEC_PER_MSEC),
    ("ms", USEC_PER_MSEC),
    ("m", USEC_PER_MINUTE),
    ("hours", USEC_PER_HOUR),
    ("hour", USEC_PER_HOUR),
    ("hr", USEC_PER_HOUR),
    ("h", USEC_PER_HOUR),
    ("days", USEC_PER_DAY),
    ("day", USEC_PER_DAY),
    ("d", USEC_PER_DAY),
    ("weeks", USEC_PER_WEEK),
    ("week", USEC_PER_WEEK),
    ("w", USEC_PER_WEEK),
    ("years", USEC_PER_YEAR),
    ("year", USEC_PER_YEAR),
    ("y", USEC_PER_YEAR),
    ("usec", 1),
    ("us", 1),
];
const USEC_PER_MSEC: u64 = 1000;

fn whitespace(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

fn starts_with(s: &[u8], prefix: &str) -> bool {
    s.len() >= prefix.len() && &s[..prefix.len()] == prefix.as_bytes()
}

/// `parse_sec` — "<num>[.<frac>]<ws><suffix>" repeated; usec result.
fn parse_sec(t: &[u8]) -> Result<u64, i32> {
    let mut p = 0usize;
    let mut r: u64 = 0;
    let mut something = false;
    loop {
        while p < t.len() && whitespace(t[p]) {
            p += 1;
        }
        if p >= t.len() {
            if !something {
                return Err(libc::EINVAL);
            }
            break;
        }
        // strtoll base 10
        set_errno(0);
        let c = match CString::new(&t[p..]) {
            Ok(c) => c,
            Err(_) => return Err(libc::EINVAL),
        };
        let mut end: *mut libc::c_char = std::ptr::null_mut();
        let l = unsafe { libc::strtoll(c.as_ptr(), &mut end, 10) };
        let consumed = unsafe { end.offset_from(c.as_ptr()) } as usize;
        let epos = p + consumed;
        if errno_now() > 0 {
            return Err(errno_now());
        }
        if l < 0 {
            return Err(libc::ERANGE);
        }
        let mut z: i64 = 0;
        let mut n = 0usize;
        let mut e = epos;
        if e < t.len() && t[e] == b'.' {
            let bpos = e + 1;
            let c2 = match CString::new(&t[bpos..]) {
                Ok(c) => c,
                Err(_) => return Err(libc::EINVAL),
            };
            set_errno(0);
            let mut end2: *mut libc::c_char = std::ptr::null_mut();
            z = unsafe { libc::strtoll(c2.as_ptr(), &mut end2, 10) };
            let consumed2 = unsafe { end2.offset_from(c2.as_ptr()) } as usize;
            e = bpos + consumed2;
            if errno_now() > 0 {
                return Err(errno_now());
            }
            if z < 0 {
                return Err(libc::ERANGE);
            }
            if e == bpos {
                return Err(libc::EINVAL);
            }
            n = e - bpos;
        } else if e == p {
            return Err(libc::EINVAL);
        }
        while e < t.len() && whitespace(t[e]) {
            e += 1;
        }
        let mut matched = false;
        for (suffix, usec) in SEC_TABLE {
            if starts_with(&t[e..], suffix) {
                let mut k = (z as u64) * usec;
                for _ in 0..n {
                    k /= 10;
                }
                r = r.wrapping_add((l as u64) * usec + k);
                p = e + suffix.len();
                something = true;
                matched = true;
                break;
            }
        }
        if !matched {
            return Err(libc::EINVAL);
        }
    }
    Ok(r)
}

/// `parse_subseconds` — ".123" / ",123" up to 6 digits.
fn parse_subseconds(t: &[u8]) -> Option<u64> {
    if t.first() != Some(&b'.') && t.first() != Some(&b',') {
        return None;
    }
    let mut ret: u64 = 0;
    let mut factor: u64 = USEC_PER_SEC / 10;
    for &c in &t[1..] {
        if !c.is_ascii_digit() || factor < 1 {
            return None;
        }
        ret += (c - b'0') as u64 * factor;
        factor /= 10;
    }
    Some(ret)
}

#[repr(C)]
struct Tm {
    tm_sec: i32,
    tm_min: i32,
    tm_hour: i32,
    tm_mday: i32,
    tm_mon: i32,
    tm_year: i32,
    tm_wday: i32,
    tm_yday: i32,
    tm_isdst: i32,
    tm_gmtoff: i64,
    tm_zone: *const libc::c_char,
}

const DAY_NR: &[(&str, i32)] = &[
    ("Sunday", 0),
    ("Sun", 0),
    ("Monday", 1),
    ("Mon", 1),
    ("Tuesday", 2),
    ("Tue", 2),
    ("Wednesday", 3),
    ("Wed", 3),
    ("Thursday", 4),
    ("Thu", 4),
    ("Friday", 5),
    ("Fri", 5),
    ("Saturday", 6),
    ("Sat", 6),
];

fn tm_zero() -> Tm {
    Tm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 0,
        tm_mon: 0,
        tm_year: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    }
}

fn localtime_r_into(t: i64, tm: &mut Tm) -> bool {
    // SAFETY: libc localtime_r fills the struct.
    unsafe {
        let tt = t as libc::time_t;
        let r = libc::localtime_r(&tt, tm as *mut Tm as *mut libc::tm);
        !r.is_null()
    }
}

fn mktime_tm(tm: &mut Tm) -> i64 {
    // SAFETY: libc mktime.
    unsafe { libc::mktime(tm as *mut Tm as *mut libc::tm) as i64 }
}

/// libc `strptime` — returns pointer past the match as offset, or -1.
fn strptime_at(t: &[u8], fmt: &str, tm: &mut Tm) -> Option<usize> {
    let cs = match CString::new(t) {
        Ok(c) => c,
        Err(_) => return None,
    };
    let cf = CString::new(fmt).unwrap();
    // SAFETY: strptime on NUL-terminated input; returns pointer to
    // the first unparsed character or NULL.
    let r = unsafe { libc::strptime(cs.as_ptr(), cf.as_ptr(), tm as *mut Tm as *mut libc::tm) };
    if r.is_null() {
        return None;
    }
    Some(unsafe { r.offset_from(cs.as_ptr()) } as usize)
}

fn starts_with_no_case(t: &[u8], name: &str) -> bool {
    t.len() >= name.len() && t[..name.len()].eq_ignore_ascii_case(name.as_bytes())
}

fn ends_with(t: &[u8], suffix: &str) -> bool {
    t.len() >= suffix.len() && &t[t.len() - suffix.len()..] == suffix.as_bytes()
}

fn epoch_seconds(t: &[u8], tm: &mut Tm) -> Option<usize> {
    // sscanf(t, "%"SCNd64"%n", &s, &c)
    let mut s: i64 = 0;
    let mut c: i32 = 0;
    let cs = CString::new(t).ok()?;
    // SAFETY: sscanf into i64/i32.
    let f = unsafe {
        libc::sscanf(
            cs.as_ptr(),
            c"%lld%n".as_ptr(),
            &mut s as *mut i64 as *mut libc::c_longlong,
            &mut c,
        )
    };
    if f < 1 {
        return None;
    }
    let st = s;
    if st < s {
        return None;
    }
    if !localtime_r_into(st, tm) {
        return None;
    }
    Some(c as usize)
}

/// `parse_timestamp_reference` — returns (usec) or negative errno.
fn parse_timestamp_reference(x: i64, t: &[u8]) -> Result<u64, i32> {
    let mut tm = tm_zero();
    if !localtime_r_into(x, &mut tm) {
        return Err(libc::EINVAL);
    }
    tm.tm_isdst = -1;

    let mut plus: u64 = 0;
    let mut minus: u64 = 0;
    let mut ret: u64 = 0;
    let mut weekday: i32 = -1;

    macro_rules! finish {
        () => {{
            let xv = mktime_tm(&mut tm);
            if xv == -1 {
                return Err(libc::EINVAL);
            }
            if weekday >= 0 && tm.tm_wday != weekday {
                return Err(libc::EINVAL);
            }
            let mut r = ret.wrapping_add((xv as u64).wrapping_mul(USEC_PER_SEC));
            if minus > r {
                return Err(libc::ERANGE);
            }
            if r.wrapping_add(plus) < r {
                return Err(libc::ERANGE);
            }
            r = r.wrapping_add(plus);
            r = r.wrapping_sub(minus);
            return Ok(r);
        }};
    }

    if t == b"now" {
        finish!();
    } else if t == b"today" {
        tm.tm_sec = 0;
        tm.tm_min = 0;
        tm.tm_hour = 0;
        finish!();
    } else if t == b"yesterday" {
        tm.tm_mday -= 1;
        tm.tm_sec = 0;
        tm.tm_min = 0;
        tm.tm_hour = 0;
        finish!();
    } else if t == b"tomorrow" {
        tm.tm_mday += 1;
        tm.tm_sec = 0;
        tm.tm_min = 0;
        tm.tm_hour = 0;
        finish!();
    } else if t.first() == Some(&b'+') {
        plus = parse_sec(&t[1..])?;
        finish!();
    } else if t.first() == Some(&b'-') {
        minus = parse_sec(&t[1..])?;
        finish!();
    } else if t.first() == Some(&b'@') {
        let body = &t[1..];
        let mut tm2 = tm.clone_shallow();
        if let Some(k) = epoch_seconds(body, &mut tm2) {
            if k == body.len() {
                tm = tm2;
                finish!();
            } else if let Some(sub) = parse_subseconds(&body[k..]) {
                tm = tm2;
                ret = sub;
                finish!();
            }
        }
        return Err(libc::EINVAL);
    } else if ends_with(t, " ago") {
        let z = &t[..t.len() - 4];
        minus = parse_sec(z)?;
        finish!();
    }

    // weekday name prefix + ' '
    let mut tt = t;
    for (name, nr) in DAY_NR {
        if starts_with_no_case(tt, name) {
            let skip = name.len();
            if tt.len() > skip && tt[skip] == b' ' {
                weekday = *nr;
                tt = &tt[skip + 1..];
                break;
            }
        }
    }

    // Full timestamps: optional subseconds after the match.
    for fmt in [
        "%y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
    ] {
        let copy = tm.clone_shallow();
        if let Some(k) = strptime_at(tt, fmt, &mut tm) {
            if k == tt.len() {
                finish!();
            } else if let Some(sub) = parse_subseconds(&tt[k..]) {
                ret = sub;
                finish!();
            }
        }
        tm = copy;
    }

    // Date+time without seconds: tm_sec = 0.
    for fmt in ["%y-%m-%d %H:%M", "%Y-%m-%d %H:%M"] {
        let copy = tm.clone_shallow();
        if let Some(k) = strptime_at(tt, fmt, &mut tm) {
            if k == tt.len() {
                tm.tm_sec = 0;
                finish!();
            }
        }
        tm = copy;
    }

    // Date only: h/m/s zeroed.
    for fmt in ["%y-%m-%d", "%Y-%m-%d"] {
        let copy = tm.clone_shallow();
        if let Some(k) = strptime_at(tt, fmt, &mut tm) {
            if k == tt.len() {
                tm.tm_sec = 0;
                tm.tm_min = 0;
                tm.tm_hour = 0;
                finish!();
            }
        }
        tm = copy;
    }

    // Time only: date = today; %H:%M:%S allows subseconds.
    {
        let copy = tm.clone_shallow();
        if let Some(k) = strptime_at(tt, "%H:%M:%S", &mut tm) {
            if k == tt.len() {
                finish!();
            } else if let Some(sub) = parse_subseconds(&tt[k..]) {
                ret = sub;
                finish!();
            }
        }
        tm = copy;
    }
    {
        let copy = tm.clone_shallow();
        if let Some(k) = strptime_at(tt, "%H:%M", &mut tm) {
            if k == tt.len() {
                tm.tm_sec = 0;
                finish!();
            }
        }
        tm = copy;
    }

    // Compact timestamp: optional subseconds.
    {
        if let Some(k) = strptime_at(tt, "%Y%m%d%H%M%S", &mut tm) {
            if k == tt.len() {
                finish!();
            } else if let Some(sub) = parse_subseconds(&tt[k..]) {
                ret = sub;
                finish!();
            }
        }
    }

    Err(libc::EINVAL)
}

impl Tm {
    fn clone_shallow(&self) -> Tm {
        Tm {
            tm_sec: self.tm_sec,
            tm_min: self.tm_min,
            tm_hour: self.tm_hour,
            tm_mday: self.tm_mday,
            tm_mon: self.tm_mon,
            tm_year: self.tm_year,
            tm_wday: self.tm_wday,
            tm_yday: self.tm_yday,
            tm_isdst: self.tm_isdst,
            tm_gmtoff: self.tm_gmtoff,
            tm_zone: self.tm_zone,
        }
    }
}

/// `ul_parse_timestamp` — usec since epoch.
pub fn ul_parse_timestamp(t: &[u8]) -> Result<u64, i32> {
    let now = unsafe { libc::time(std::ptr::null_mut()) } as i64;
    parse_timestamp_reference(now, t)
}

// ------------------------------------------------------------------
// RTC (linux/rtc.h)
// ------------------------------------------------------------------

pub const RTC_AF: u32 = 0x20; // Alarm interrupt flag in RTC reads

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RtcTime {
    pub tm_sec: i32,
    pub tm_min: i32,
    pub tm_hour: i32,
    pub tm_mday: i32,
    pub tm_mon: i32,
    pub tm_year: i32,
    pub tm_wday: i32,
    pub tm_yday: i32,
    pub tm_isdst: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct RtcWkalrm {
    pub enabled: u8,
    pub pending: u8,
    pub pad: [u8; 6],
    pub time: RtcTime,
}

const fn _ior(t: u32, nr: u32, size: u32) -> libc::c_ulong {
    ((2u64 << 30) | ((t as u64) << 8) | nr as u64 | ((size as u64) << 16)) as libc::c_ulong
}
const fn _iow(t: u32, nr: u32, size: u32) -> libc::c_ulong {
    ((1u64 << 30) | ((t as u64) << 8) | nr as u64 | ((size as u64) << 16)) as libc::c_ulong
}

impl RtcWkalrm {
    /// Zeroed wakealarm struct (enabled=0).
    pub fn zeroed() -> Self {
        Self {
            enabled: 0,
            pending: 0,
            pad: [0; 6],
            time: RtcTime {
                tm_sec: 0,
                tm_min: 0,
                tm_hour: 0,
                tm_mday: 0,
                tm_mon: 0,
                tm_year: 0,
                tm_wday: 0,
                tm_yday: 0,
                tm_isdst: 0,
            },
        }
    }
}

pub const RTC_RD_TIME: libc::c_ulong = _ior(b'p' as u32, 0x09, 36);
pub const RTC_WKALM_SET: libc::c_ulong = _iow(b'p' as u32, 0x0f, 40);
pub const RTC_WKALM_RD: libc::c_ulong = _ior(b'p' as u32, 0x10, 40);

// ------------------------------------------------------------------
// rtcwake control
// ------------------------------------------------------------------

pub const OFF_MODE: i32 = 0;
pub const NO_MODE: i32 = 1;
pub const ON_MODE: i32 = 2;
pub const DISABLE_MODE: i32 = 3;
pub const SHOW_MODE: i32 = 4;
pub const SYSFS_MODE: i32 = 5;

pub const RTCWAKE_MODES: &[&str] = &["off", "no", "on", "disable", "show"];

pub const PATH_ADJTIME: &str = "/etc/adjtime";
pub const PATH_SHUTDOWN: &str = "/sbin/shutdown";
pub const PATH_POWEROFF: &str = "/sbin/poweroff";
pub const SYS_WAKEUP_TMPL: &str = "/sys/class/rtc/%s/device/power/wakeup";
pub const SYS_POWER_STATE: &str = "/sys/power/state";
pub const DEFAULT_RTC_DEVICE: &str = "/dev/rtc0";

#[derive(Clone, Copy, PartialEq)]
pub enum ClockMode {
    Auto,
    Utc,
    Local,
}

pub struct Control {
    pub mode_str: String,
    pub adjfile: String,
    pub clock_mode: ClockMode,
    pub sys_time: i64,
    pub rtc_time: i64,
    pub verbose: bool,
    pub dryrun: bool,
    pub possible_modes: Option<Vec<String>>,
}

/// `is_wakeup_enabled` — read /sys/class/rtc/<dev>/device/power/wakeup.
pub fn is_wakeup_enabled(devname: &str) -> bool {
    let skip = if devname.starts_with("/dev/") { 5 } else { 0 };
    let path = SYS_WAKEUP_TMPL.replace("%s", &devname[skip.min(devname.len())..]);
    let Ok(content) = std::fs::read_to_string(&path) else {
        warn_errno(&format!("cannot open {}", path), errno_now());
        return false;
    };
    // fgets one line, strip trailing '\n', compare "enabled"
    let line = content.lines().next().unwrap_or("");
    // C fgets reads up to sizeof(buf)-1 = 127 chars; if no '\n' in
    // first 127 bytes -> return 0. Approximate: require newline present
    // within the first line read.
    let first = &content[..content.len().min(127)];
    if !first.contains('\n') {
        return false;
    }
    line == "enabled"
}

/// `get_sys_power_states` — read /sys/power/state, split on " \n".
pub fn get_sys_power_states(ctl: &mut Control) -> Option<&Vec<String>> {
    if ctl.possible_modes.is_none() {
        let Ok(content) = std::fs::read_to_string(SYS_POWER_STATE) else {
            return None;
        };
        // read() up to 255 bytes then NUL; split on ' ' and '\n'
        let buf = &content[..content.len().min(255)];
        let modes: Vec<String> = buf
            .split([' ', '\n'])
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        ctl.possible_modes = Some(modes);
    }
    ctl.possible_modes.as_ref()
}

/// `list_modes`.
pub fn list_modes(ctl: &mut Control) -> ! {
    let modes = get_sys_power_states(ctl);
    match modes {
        None => errx(1, &format!("could not read: {}", SYS_POWER_STATE)),
        Some(ms) => {
            let mut out = String::new();
            for m in ms {
                out.push_str(m);
                out.push(' ');
            }
            for m in RTCWAKE_MODES {
                out.push_str(m);
                out.push(' ');
            }
            out.push('\n');
            stdout_write(&out);
            close_stdout_or_exit(0);
        }
    }
}

/// `get_rtc_mode` — SYSFS_MODE if in /sys/power/state, else static idx, -EINVAL.
pub fn get_rtc_mode(ctl: &mut Control, s: &str) -> i32 {
    if let Some(modes) = get_sys_power_states(ctl) {
        if modes.iter().any(|m| m == s) {
            return SYSFS_MODE;
        }
    }
    for (i, m) in RTCWAKE_MODES.iter().enumerate() {
        if *m == s {
            return i as i32;
        }
    }
    -libc::EINVAL
}

/// `open_dev_rtc` — "/dev"-prefixed names verbatim, else "/dev/"+name.
pub fn open_dev_rtc(devname: &str) -> i32 {
    let devpath = if devname.starts_with("/dev") {
        devname.to_string()
    } else {
        format!("/dev/{}", devname)
    };
    let c = CString::new(devpath.as_str()).unwrap_or_default();
    // SAFETY: plain open(2).
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        err_errno(
            1,
            &format!("{}: unable to find device", devpath),
            errno_now(),
        );
    }
    fd
}

/// `skip_fline` + read third line of adjtime; sets clock_mode.
/// Returns false on any failure (caller prints "assuming UTC").
pub fn read_clock_mode(ctl: &mut Control) -> bool {
    use std::io::{BufRead, BufReader};
    let Ok(f) = std::fs::File::open(&ctl.adjfile) else {
        return false;
    };
    let mut r = BufReader::new(f);
    let mut line = String::new();
    // skip two lines
    for _ in 0..2 {
        line.clear();
        match r.read_line(&mut line) {
            Ok(0) | Err(_) => return false,
            _ => {}
        }
    }
    line.clear();
    match r.read_line(&mut line) {
        Ok(0) | Err(_) => return false,
        _ => {}
    }
    // linebuf is 8 bytes: fgets reads at most 7 chars + NUL!
    let buf8 = &line.as_bytes()[..line.len().min(7)];
    let s = String::from_utf8_lossy(buf8);
    if s.starts_with("UTC") {
        ctl.clock_mode = ClockMode::Utc;
    } else if s.starts_with("LOCAL") {
        ctl.clock_mode = ClockMode::Local;
    } else if ctl.verbose {
        warnx(&format!("unexpected third line in: {}: {}", ctl.adjfile, s));
    }
    true
}

fn tm_from_rtc(rtc: &RtcTime) -> Tm {
    let mut tm = tm_zero();
    tm.tm_sec = rtc.tm_sec;
    tm.tm_min = rtc.tm_min;
    tm.tm_hour = rtc.tm_hour;
    tm.tm_mday = rtc.tm_mday;
    tm.tm_mon = rtc.tm_mon;
    tm.tm_year = rtc.tm_year;
    tm.tm_isdst = -1;
    tm
}

/// `get_basetimes` — RTC_RD_TIME + time(NULL) + mktime; verbose dump.
pub fn get_basetimes(ctl: &mut Control, fd: i32) -> bool {
    if ctl.clock_mode == ClockMode::Utc {
        // xsetenv("TZ", "UTC", 1); tzset();
        unsafe {
            libc::setenv(c"TZ".as_ptr(), c"UTC".as_ptr(), 1);
            libc::tzset();
        }
    }
    let mut rtc = RtcTime {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 0,
        tm_mon: 0,
        tm_year: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
    };
    // SAFETY: RTC_RD_TIME ioctl.
    if unsafe { libc::ioctl(fd, RTC_RD_TIME, &mut rtc) } < 0 {
        warn_errno("read rtc time failed", errno_now());
        return false;
    }
    ctl.sys_time = unsafe { libc::time(std::ptr::null_mut()) } as i64;
    if ctl.sys_time == -1 {
        warn_errno("read system time failed", errno_now());
        return false;
    }
    let mut tm = tm_from_rtc(&rtc);
    ctl.rtc_time = mktime_tm(&mut tm);
    if ctl.rtc_time == -1 {
        warn_errno("convert rtc time failed", errno_now());
        return false;
    }
    if ctl.verbose {
        extern "C" {
            static timezone: libc::c_long;
            static tzname: [*const libc::c_char; 2];
            static daylight: libc::c_int;
        }
        let mut out = String::new();
        out.push_str(&format!("\tdelta   = {}\n", ctl.sys_time - ctl.rtc_time));
        // SAFETY: libc globals populated by tzset/localtime.
        unsafe {
            out.push_str(&format!("\ttzone   = {}\n", timezone));
            let dn = if daylight != 0 { 1 } else { 0 };
            let name = CStr::from_ptr(tzname[dn]).to_string_lossy();
            out.push_str(&format!("\ttzname  = {}\n", name));
        }
        let mut tm2 = tm_zero();
        localtime_r_into(ctl.sys_time, &mut tm2);
        let mut s = [0u8; 64];
        let p = unsafe {
            libc::asctime_r(
                &tm2 as *const Tm as *const libc::tm,
                s.as_mut_ptr() as *mut libc::c_char,
            )
        };
        let _ = p;
        let sys = String::from_utf8_lossy(&s)
            .trim_end_matches('\0')
            .to_string();
        out.push_str(&format!("\tsystime = {}, (UTC) {}", ctl.sys_time, sys));
        let mut tm3 = tm_zero();
        localtime_r_into(ctl.rtc_time, &mut tm3);
        let mut s2 = [0u8; 64];
        unsafe {
            libc::asctime_r(
                &tm3 as *const Tm as *const libc::tm,
                s2.as_mut_ptr() as *mut libc::c_char,
            );
        }
        let rtc_s = String::from_utf8_lossy(&s2)
            .trim_end_matches('\0')
            .to_string();
        out.push_str(&format!(
            "\n\trtctime = {}, (UTC) {}\n",
            ctl.rtc_time, rtc_s
        ));
        stdout_write(&out);
    }
    true
}

/// `setup_alarm` — localtime_r(wakeup) into rtc_wkalrm; RTC_WKALM_SET.
pub fn setup_alarm(ctl: &Control, fd: i32, wakeup: i64) -> bool {
    let mut tm = tm_zero();
    // SAFETY: localtime_r.
    unsafe {
        libc::localtime_r(
            &(wakeup as libc::time_t),
            &mut tm as *mut Tm as *mut libc::tm,
        );
    }
    let mut wake = RtcWkalrm {
        enabled: 1,
        pending: 0,
        pad: [0; 6],
        time: RtcTime {
            tm_sec: tm.tm_sec,
            tm_min: tm.tm_min,
            tm_hour: tm.tm_hour,
            tm_mday: tm.tm_mday,
            tm_mon: tm.tm_mon,
            tm_year: tm.tm_year,
            tm_wday: -1,
            tm_yday: -1,
            tm_isdst: -1,
        },
    };
    if !ctl.dryrun && unsafe { libc::ioctl(fd, RTC_WKALM_SET, &mut wake) } < 0 {
        warn_errno("set rtc wake alarm failed", errno_now());
        return false;
    }
    true
}

/// `ctime_r` into a 26-byte buffer + NUL semantics of C `ctime`.
pub fn ctime_str(t: i64) -> String {
    // SAFETY: ctime_r.
    unsafe {
        let mut buf = [0u8; 64];
        let r = libc::ctime_r(&(t as libc::time_t), buf.as_mut_ptr() as *mut libc::c_char);
        if r.is_null() {
            return String::new();
        }
        CStr::from_ptr(buf.as_ptr() as *const libc::c_char)
            .to_string_lossy()
            .into_owned()
    }
}

/// `print_alarm` — RTC_WKALM_RD, print "alarm: off/on  <ctime>".
pub fn print_alarm(ctl: &Control, fd: i32) -> bool {
    let mut wake = RtcWkalrm {
        enabled: 0,
        pending: 0,
        pad: [0; 6],
        time: RtcTime {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 0,
            tm_mday: 0,
            tm_mon: 0,
            tm_year: 0,
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
        },
    };
    // SAFETY: RTC_WKALM_RD ioctl.
    if unsafe { libc::ioctl(fd, RTC_WKALM_RD, &mut wake) } < 0 {
        warn_errno("read rtc alarm failed", errno_now());
        return false;
    }
    if wake.enabled != 1 || wake.time.tm_year == -1 {
        stdout_write("alarm: off\n");
        return true;
    }
    let mut tm = tm_zero();
    tm.tm_sec = wake.time.tm_sec;
    tm.tm_min = wake.time.tm_min;
    tm.tm_hour = wake.time.tm_hour;
    tm.tm_mday = wake.time.tm_mday;
    tm.tm_mon = wake.time.tm_mon;
    tm.tm_year = wake.time.tm_year;
    tm.tm_isdst = -1;
    let mut alarm = mktime_tm(&mut tm);
    if alarm == -1 {
        warn_errno("convert time failed", errno_now());
        return false;
    }
    alarm += ctl.sys_time - ctl.rtc_time;
    stdout_write(&format!("alarm: on  {}", ctime_str(alarm)));
    true
}

/// `wait_stdin` — poll+tcflush loop (isatty only).
pub fn wait_stdin(ctl: &Control) {
    let mut tries = 0;
    while tries < 8 {
        let mut pfd = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: poll on stdin.
        let r = unsafe { libc::poll(&mut pfd, 1, 10) };
        if r != 1 {
            break;
        }
        if ctl.verbose {
            warnx("discarding stdin");
        }
        unsafe { libc::usleep(250_000) };
        unsafe { libc::tcflush(0, libc::TCIFLUSH) };
        tries += 1;
    }
}

/// `suspend_system` — write mode to /sys/power/state (unless dry-run).
pub fn suspend_system(ctl: &Control) {
    let path = CString::new(SYS_POWER_STATE).unwrap();
    // SAFETY: fopen/fprintf/fflush/fclose on libc FILE.
    unsafe {
        let f = libc::fopen(path.as_ptr(), c"w".as_ptr());
        if f.is_null() {
            warn_errno(&format!("cannot open {}", SYS_POWER_STATE), errno_now());
            return;
        }
        if !ctl.dryrun {
            if libc::isatty(0) == 1 {
                wait_stdin(ctl);
            }
            let line = format!("{}\n", ctl.mode_str);
            let c = CString::new(line).unwrap_or_default();
            libc::fprintf(f, c"%s".as_ptr(), c.as_ptr());
            libc::fflush(f);
        }
        // close_stream(): fclose + error check -> errx("write error")
        let failed = libc::ferror(f) != 0;
        let e = errno_now();
        if libc::fclose(f) != 0 || failed {
            let _ = e;
            errx(1, "write error");
        }
    }
}

/// `ul_path_write_string(NULL, "-1000", "/proc/self/oom_score_adj")`.
pub fn write_oom_adj() {
    let _ = std::fs::write("/proc/self/oom_score_adj", "-1000");
}

// ------------------------------------------------------------------
// main-facing wrappers (unsafe kept inside the library)
// ------------------------------------------------------------------

/// usleep wrapper.
pub fn sleep_us(usec: u64) {
    // SAFETY: plain usleep.
    unsafe { libc::usleep(usec as libc::useconds_t) };
}

/// close(2) wrapper.
pub fn close_fd(fd: i32) {
    // SAFETY: close on a valid fd.
    unsafe { libc::close(fd) };
}

/// RTC_WKALM_RD.
pub fn wkalrm_read(fd: i32, wake: &mut RtcWkalrm) -> bool {
    // SAFETY: ioctl on rtc fd.
    unsafe { libc::ioctl(fd, RTC_WKALM_RD, wake) >= 0 }
}

/// RTC_WKALM_SET.
pub fn wkalrm_set(fd: i32, wake: &mut RtcWkalrm) -> bool {
    // SAFETY: ioctl on rtc fd.
    unsafe { libc::ioctl(fd, RTC_WKALM_SET, wake) >= 0 }
}

/// read(2) up to n bytes (for the ON_MODE rtc poll loop).
pub fn read_bytes(fd: i32, buf: &mut [u8]) -> isize {
    // SAFETY: read on rtc fd.
    unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) }
}

/// access(path, X_OK).
pub fn x_access(path: &str) -> bool {
    let c = match CString::new(path) {
        Ok(c) => c,
        Err(_) => return false,
    };
    // SAFETY: access(2).
    unsafe { libc::access(c.as_ptr(), libc::X_OK) == 0 }
}

/// execv(path, [path]) — returns only on failure.
pub fn execv(path: &str) -> ! {
    let c = CString::new(path).unwrap_or_default();
    let arg0 = c.clone();
    let ptrs = [c.as_ptr(), arg0.as_ptr(), std::ptr::null()];
    // SAFETY: execv with a valid NUL-terminated argv.
    unsafe { libc::execv(c.as_ptr(), ptrs.as_ptr()) };
    warn_errno(&format!("failed to execute {}", path), errno_now());
    std::process::exit(127);
}

/// sync(2).
pub fn sync_fs() {
    // SAFETY: sync.
    unsafe { libc::sync() };
}
