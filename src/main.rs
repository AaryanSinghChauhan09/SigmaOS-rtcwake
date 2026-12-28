// SPDX-License-Identifier: GPL-3.0-or-later
//! `rtcwake` — enter a system sleep state until a specified wakeup time.
//!
//! Faithful port of util-linux 2.41.3 `sys-utils/rtcwake.c`.

#![forbid(unsafe_code)]

use sigmaos_rtcwake as rw;
use std::env;
use std::os::unix::ffi::OsStrExt;
use std::process::exit;
use std::sync::OnceLock;

static ARGV0: OnceLock<String> = OnceLock::new();
static PROG: OnceLock<String> = OnceLock::new();

fn argv0_raw() -> &'static str {
    ARGV0.get().map(String::as_str).unwrap_or("rtcwake")
}
fn prog() -> &'static str {
    PROG.get().map(String::as_str).unwrap_or("rtcwake")
}

fn usage() -> ! {
    let mut out = String::new();
    out.push('\n');
    out.push_str("Usage:\n");
    out.push_str(&format!(" {} [options]\n", prog()));
    out.push_str("\nEnter a system sleep state until a specified wakeup time.\n\n");
    out.push_str("Options:\n");
    out.push_str(" -a, --auto               reads the clock mode from adjust file (default)\n");
    out.push_str(&format!(
        " -A, --adjfile <file>     specifies the path to the adjust file\n                            the default is {}\n",
        rw::PATH_ADJTIME
    ));
    out.push_str("     --date <timestamp>   date time of timestamp to wake\n");
    out.push_str(" -d, --device <device>    select rtc device (rtc0|rtc1|...)\n");
    out.push_str(" -n, --dry-run            does everything, but suspend\n");
    out.push_str(" -l, --local              RTC uses local timezone\n");
    out.push_str("     --list-modes         list available modes\n");
    out.push_str(" -m, --mode <mode>        standby|mem|... sleep mode\n");
    out.push_str(" -s, --seconds <seconds>  seconds to sleep\n");
    out.push_str(" -t, --time <time_t>      time to wake\n");
    out.push_str(" -u, --utc                RTC uses UTC\n");
    out.push_str(" -v, --verbose            verbose messages\n\n");
    out.push_str(" -h, --help               display this help\n");
    out.push_str(" -V, --version            display version\n\n");
    out.push_str("For more details see rtcwake(8).\n");
    rw::stdout_write(&out);
    rw::close_stdout_or_exit(0);
}

fn version() -> ! {
    rw::stdout_write("rtcwake from util-linux 2.41.3\n");
    rw::close_stdout_or_exit(0);
}

/// getopt diagnostic + Try-line, exit 1.
fn gopt_err(msg: &str) -> ! {
    rw::stderr_write(&format!("{}: {}\n", argv0_raw(), msg));
    rw::stderr_write(&format!("Try '{} --help' for more information.\n", prog()));
    exit(1);
}

/// Long option table in C declaration order: (name, val, has_arg).
/// `val` is the getopt return: option char, OPT_DATE, or OPT_LIST.
const OPT_DATE: i32 = 128; // CHAR_MAX + 1
const OPT_LIST: i32 = 129; // CHAR_MAX + 2

const LONGOPTS: &[(&str, i32, bool)] = &[
    ("adjfile", b'A' as i32, true),
    ("auto", b'a' as i32, false),
    ("dry-run", b'n' as i32, false),
    ("local", b'l' as i32, false),
    ("utc", b'u' as i32, false),
    ("verbose", b'v' as i32, false),
    ("version", b'V' as i32, false),
    ("help", b'h' as i32, false),
    ("mode", b'm' as i32, true),
    ("device", b'd' as i32, true),
    ("seconds", b's' as i32, true),
    ("time", b't' as i32, true),
    ("date", OPT_DATE, true),
    ("list-modes", OPT_LIST, false),
];

/// `option_to_longopt` — long name for a val, None if none.
fn option_to_longopt(val: i32) -> Option<&'static str> {
    LONGOPTS
        .iter()
        .find(|(_, v, _)| *v == val)
        .map(|(n, _, _)| *n)
}

/// `err_exclusive_options` — excl groups, ASCII-sorted members.
/// status[e] holds the first-seen val per group.
fn excl_check(val: i32, status: &mut [i32; 2]) {
    const EXCL: [[i32; 16]; 2] = [
        [
            b'a' as i32,
            b'l' as i32,
            b'u' as i32,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ],
        [
            b's' as i32,
            b't' as i32,
            OPT_DATE,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ],
    ];
    for (e, group) in EXCL.iter().enumerate() {
        if group[0] == 0 || group[0] > val {
            continue;
        }
        for &op in group.iter() {
            if op == 0 || op > val {
                break;
            }
            if op != val {
                continue;
            }
            if status[e] == 0 {
                status[e] = val;
            } else if status[e] != val {
                let mut msg = format!("{}: mutually exclusive arguments:", prog());
                for &m in group.iter() {
                    if m == 0 {
                        break;
                    }
                    if let Some(n) = option_to_longopt(m) {
                        msg.push_str(&format!(" --{}", n));
                    } else if (0x21..=0x7e).contains(&m) {
                        msg.push_str(&format!(" -{}", m as u8 as char));
                    }
                }
                msg.push('\n');
                rw::stderr_write(&msg);
                exit(1);
            }
            break;
        }
    }
}

struct Parsed {
    ctl: rw::Control,
    devname: String,
    suspend: i32,
    alarm: i64,
    seconds: i64,
}

/// Apply one resolved option (the C switch), including excl check.
fn apply(p: &mut Parsed, val: i32, arg: Option<&[u8]>, excl_st: &mut [i32; 2]) {
    excl_check(val, excl_st);
    let argstr = || String::from_utf8_lossy(arg.unwrap_or(b"")).into_owned();
    let argbytes = || arg.unwrap_or(b"").to_vec();
    match val {
        x if x == b'A' as i32 => p.ctl.adjfile = argstr(),
        x if x == b'a' as i32 => p.ctl.clock_mode = rw::ClockMode::Auto,
        x if x == b'd' as i32 => p.devname = argstr(),
        x if x == b'l' as i32 => p.ctl.clock_mode = rw::ClockMode::Local,
        x if x == OPT_LIST => rw::list_modes(&mut p.ctl),
        x if x == b'm' as i32 => {
            let s = argstr();
            let r = rw::get_rtc_mode(&mut p.ctl, &s);
            if r < 0 {
                rw::errx(1, &format!("unrecognized suspend state '{}'", s));
            }
            p.suspend = r;
            p.ctl.mode_str = s;
        }
        x if x == b'n' as i32 => p.ctl.dryrun = true,
        x if x == b's' as i32 => {
            p.seconds = rw::strtotime_or_err(&argbytes(), "invalid seconds argument");
        }
        x if x == b't' as i32 => {
            p.alarm = rw::strtotime_or_err(&argbytes(), "invalid time argument");
        }
        x if x == OPT_DATE => {
            let b = argbytes();
            match rw::ul_parse_timestamp(&b) {
                Ok(usec) => p.alarm = (usec / 1_000_000) as i64,
                Err(_) => rw::errx(
                    1,
                    &format!("invalid time value \"{}\"", String::from_utf8_lossy(&b)),
                ),
            }
        }
        x if x == b'u' as i32 => p.ctl.clock_mode = rw::ClockMode::Utc,
        x if x == b'v' as i32 => p.ctl.verbose = true,
        x if x == b'V' as i32 => version(),
        x if x == b'h' as i32 => usage(),
        _ => unreachable!(),
    }
}

/// getopt_long("A:ahd:lm:ns:t:uVv") emulation — permuting.
fn getopt(args: &[Vec<u8>]) -> Parsed {
    let mut p = Parsed {
        ctl: rw::Control {
            mode_str: "suspend".to_string(),
            adjfile: rw::PATH_ADJTIME.to_string(),
            clock_mode: rw::ClockMode::Auto,
            sys_time: 0,
            rtc_time: 0,
            verbose: false,
            dryrun: false,
            possible_modes: None,
        },
        devname: rw::DEFAULT_RTC_DEVICE.to_string(),
        suspend: rw::SYSFS_MODE,
        alarm: 0,
        seconds: 0,
    };
    let mut excl_st = [0i32; 2];
    let posix = env::var_os("POSIXLY_CORRECT").is_some();
    let mut i = 0usize;
    let mut boundary = false;
    while i < args.len() {
        let a = &args[i];
        if boundary {
            break; // operands after -- are ignored by rtcwake (no operands used)
        }
        let b = a.as_slice();
        if b == b"--" {
            boundary = true;
            i += 1;
            continue;
        }
        if b.len() <= 1 || b[0] != b'-' {
            if posix {
                break;
            }
            i += 1;
            continue;
        }
        if b[1] == b'-' {
            // long option
            let body = &b[2..];
            let eq = body.iter().position(|&c| c == b'=');
            let (name, attached) = match eq {
                Some(p) => (&body[..p], Some(&body[p + 1..])),
                None => (body, None),
            };
            let mut cands: Vec<&'static str> = Vec::new();
            for (lname, _, _) in LONGOPTS {
                if lname.as_bytes().starts_with(name) {
                    cands.push(*lname);
                }
            }
            let elem_str = String::from_utf8_lossy(b);
            let chosen = if cands.len() == 1 {
                cands[0]
            } else if cands.iter().any(|l| l.as_bytes() == name) {
                *cands.iter().find(|l| l.as_bytes() == name).unwrap()
            } else if cands.is_empty() {
                gopt_err(&format!("unrecognized option '{elem_str}'"));
            } else {
                let list: String = cands.iter().map(|c| format!(" '--{c}'")).collect();
                gopt_err(&format!(
                    "option '{elem_str}' is ambiguous; possibilities:{list}"
                ));
            };
            let (_, val, req) = *LONGOPTS.iter().find(|(l, _, _)| *l == chosen).unwrap();
            let arg: Option<Vec<u8>> = if let Some(v) = attached {
                Some(v.to_vec())
            } else if req {
                i += 1;
                if i >= args.len() {
                    gopt_err(&format!("option '--{chosen}' requires an argument"));
                }
                Some(args[i].clone())
            } else {
                None
            };
            if !req && attached.is_some() {
                gopt_err(&format!("option '--{chosen}' doesn't allow an argument"));
            }
            apply(&mut p, val, arg.as_deref(), &mut excl_st);
            i += 1;
            continue;
        }
        // short cluster — getopt string "A:ahd:lm:ns:t:uVv"
        let mut j = 1usize;
        while j < b.len() {
            let c = b[j];
            let val = match c {
                b'A' | b'd' | b'm' | b's' | b't' => Some((c as i32, true)),
                b'a' | b'h' | b'l' | b'n' | b'u' | b'V' | b'v' => Some((c as i32, false)),
                _ => None,
            };
            match val {
                None => {
                    let mut bytes = format!("{}: invalid option -- '", argv0_raw()).into_bytes();
                    bytes.push(c);
                    bytes.extend_from_slice(b"'\n");
                    use std::io::Write;
                    let _ = std::io::stderr().write_all(&bytes);
                    eprintln!("Try '{} --help' for more information.", prog());
                    exit(1);
                }
                Some((v, req)) => {
                    let argb: Option<Vec<u8>> = if req {
                        if j + 1 < b.len() {
                            Some(b[j + 1..].to_vec())
                        } else {
                            i += 1;
                            if i >= args.len() {
                                gopt_err(&format!(
                                    "option requires an argument -- '{}'",
                                    c as char
                                ));
                            }
                            Some(args[i].clone())
                        }
                    } else {
                        None
                    };
                    if req {
                        j = b.len();
                    }
                    apply(&mut p, v, argb.as_deref(), &mut excl_st);
                }
            }
            j += 1;
        }
        i += 1;
    }
    p
}

fn main() {
    let raw0 = env::args_os()
        .next()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "rtcwake".to_string());
    let _ = ARGV0.set(raw0);
    let base = std::path::Path::new(argv0_raw())
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "rtcwake".to_string());
    let _ = PROG.set(base);
    rw::set_prog(prog());
    rw::init();

    let args: Vec<Vec<u8>> = env::args_os()
        .skip(1)
        .map(|a| a.as_bytes().to_vec())
        .collect();
    let mut p = getopt(&args);

    // C main() flow after getopt.
    if p.ctl.clock_mode == rw::ClockMode::Auto && !rw::read_clock_mode(&mut p.ctl) {
        rw::stdout_write(&format!("{}: assuming RTC uses UTC ...\n", prog()));
        p.ctl.clock_mode = rw::ClockMode::Utc;
    }

    if p.ctl.verbose {
        rw::stdout_write(if p.ctl.clock_mode == rw::ClockMode::Utc {
            "Using UTC time.\n"
        } else {
            "Using local time.\n"
        });
    }

    if p.alarm == 0 && p.seconds == 0 && p.suspend != rw::DISABLE_MODE && p.suspend != rw::SHOW_MODE
    {
        rw::errx(
            1,
            "must provide wake time (see --seconds, --time and --date options)",
        );
    }

    let fd = rw::open_dev_rtc(&p.devname);

    if p.suspend != rw::ON_MODE && p.suspend != rw::NO_MODE && !rw::is_wakeup_enabled(&p.devname) {
        rw::errx(1, &format!("{} not enabled for wakeup events", p.devname));
    }

    if !rw::get_basetimes(&mut p.ctl, fd) {
        exit(1);
    }

    if p.ctl.verbose {
        rw::stdout_write(&format!(
            "alarm {}, sys_time {}, rtc_time {}, seconds {}\n",
            p.alarm, p.ctl.sys_time, p.ctl.rtc_time, p.seconds
        ));
    }

    let mut rc = 0i32;
    let mut alarm = p.alarm;

    if p.suspend != rw::DISABLE_MODE && p.suspend != rw::SHOW_MODE {
        if alarm != 0 {
            if alarm < p.ctl.sys_time {
                let s = rw::ctime_str(alarm);
                rw::errx(1, &format!("time doesn't go backward to {}", s));
            }
            alarm -= p.ctl.sys_time - p.ctl.rtc_time;
        } else {
            alarm = p.ctl.rtc_time + p.seconds + 1;
        }
        if !rw::setup_alarm(&p.ctl, fd, alarm) {
            exit(1);
        }
        let s = rw::ctime_str(alarm);
        if p.suspend == rw::NO_MODE || p.suspend == rw::ON_MODE {
            rw::stdout_write(&format!("{}: wakeup using {} at {}", prog(), p.devname, s));
        } else {
            rw::stdout_write(&format!(
                "{}: wakeup from \"{}\" using {} at {}",
                prog(),
                p.ctl.mode_str,
                p.devname,
                s
            ));
        }
        rw::flush_stdout().ok();
        rw::sleep_us(10_000);
    }

    match p.suspend {
        rw::NO_MODE => {
            if p.ctl.verbose {
                rw::stdout_write("suspend mode: no; leaving\n");
            }
            p.ctl.dryrun = true;
        }
        rw::OFF_MODE => {
            // access(X_OK)
            if rw::x_access(rw::PATH_SHUTDOWN) {
                if p.ctl.verbose {
                    rw::stdout_write(&format!(
                        "suspend mode: off; executing {}\n",
                        rw::PATH_SHUTDOWN
                    ));
                }
                if !p.ctl.dryrun {
                    rw::execv(rw::PATH_SHUTDOWN);
                }
            } else if rw::x_access(rw::PATH_POWEROFF) {
                if p.ctl.verbose {
                    rw::stdout_write(&format!(
                        "suspend mode: off; executing {}\n",
                        rw::PATH_POWEROFF
                    ));
                }
                if !p.ctl.dryrun {
                    rw::execv(rw::PATH_POWEROFF);
                }
            } else {
                rw::warnx("failed to find shutdown command");
                rc = 127;
            }
        }
        rw::ON_MODE => {
            if p.ctl.verbose {
                rw::stdout_write("suspend mode: on; reading rtc\n");
            }
            if !p.ctl.dryrun {
                loop {
                    let mut buf = [0u8; 8];
                    let t = rw::read_bytes(fd, &mut buf);
                    if t < 0 {
                        rw::warn_errno("rtc read failed", rw::errno_now());
                        break;
                    }
                    let data = u64::from_le_bytes(buf);
                    if p.ctl.verbose {
                        rw::stdout_write(&format!("... {}: {:03x}\n", p.devname, data));
                    }
                    if data & rw::RTC_AF as u64 != 0 {
                        break;
                    }
                }
            }
        }
        rw::DISABLE_MODE => {
            if p.ctl.verbose {
                rw::stdout_write("suspend mode: disable; disabling alarm\n");
            }
        }
        rw::SHOW_MODE => {
            if p.ctl.verbose {
                rw::stdout_write("suspend mode: show; printing alarm info\n");
            }
            if !rw::print_alarm(&p.ctl, fd) {
                rc = 1;
            }
            p.ctl.dryrun = true;
        }
        _ => {
            if p.ctl.verbose {
                rw::stdout_write(&format!(
                    "suspend mode: {}; suspending system\n",
                    p.ctl.mode_str
                ));
            }
            rw::sync_fs();
            rw::suspend_system(&p.ctl);
        }
    }

    if !p.ctl.dryrun {
        let mut wake = rw::RtcWkalrm::zeroed();
        if !rw::wkalrm_read(fd, &mut wake) {
            rw::warn_errno("read rtc alarm failed", rw::errno_now());
            rc = 1;
        } else {
            wake.enabled = 0;
            if !rw::wkalrm_set(fd, &mut wake) {
                rw::warn_errno("disable rtc alarm interrupt failed", rw::errno_now());
                rc = 1;
            }
        }
    }

    rw::close_fd(fd);
    rw::close_stdout_or_exit(rc);
}
