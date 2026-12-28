// The oomkiller's decisions, with no I/O: whether memory is past the line,
// which process dies, and what the journal says about it. `daemon.vlt` feeds
// this real readings; the tests here feed it chosen ones, which is what makes
// every branch reachable without a machine that is actually out of memory.
//
// There is no float here. Voltaic has no `as`, so there is no u64 -> f64 cast
// to reach for, and the arithmetic is integer: exact for the threshold, and
// half-up rounding for the log figures.

// Kill when used memory reaches this percentage of total.
pub const MEMORY_THRESHOLD_PERCENT: u64 = 90;

// Longest command line a log line carries, ellipsis included.
pub const CMDLINE_LOG_CHARS: usize = 240;

const KIB: u64 = 1024;

const MIB: u64 = 1048576;

const GIB: u64 = 1073741824;

// A candidate victim, as the process table read it from sysinfo and /proc.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub uid: u32,
    pub memory: u64,
    pub name: String,
    pub cmdline: String,
}

// One memory reading, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    pub used: u64,
    pub total: u64,
}

// What one check did. Under the threshold nothing happens; over it, the
// largest owned process is killed, or the kill fails, or there is none.
#[derive(Debug, Clone, PartialEq)]
pub enum Tick {
    Idle,
    NoVictim(Reading),
    Killed(Reading, ProcessInfo),
    KillFailed(Reading, ProcessInfo, String),
}
#[allow(unused_imports)]
use Tick::*;

// A journal line: Info goes to stdout, Warn to stderr.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Info(String),
    Warn(String),
}
#[allow(unused_imports)]
use Line::*;

// `num / den` rounded half-up, to two decimals for scale 100 and one otherwise;
// `0.0` for a zero `den`. u128, so `num * scale` cannot overflow for any u64
// figure scaled up first (a byte count, or used bytes times 100).
fn decimal(num: u128, den: u128, scale: u128) -> String {
    let r = (num * scale + den / 2).checked_div(den).unwrap_or(0);
    let whole = r / scale;
    let frac = r % scale;
    if scale == 100 {
        format!("{whole}.{frac:02}")
    } else {
        format!("{whole}.{frac}")
    }
}

// A byte count for humans: `1.28 GiB`, `3.0 MiB`, `512 B`.
pub fn format_bytes(bytes: u64) -> String {
    if bytes >= GIB {
        format!("{} GiB", decimal(u128::from(bytes), u128::from(GIB), 100))
    } else if bytes >= MIB {
        format!("{} MiB", decimal(u128::from(bytes), u128::from(MIB), 10))
    } else if bytes >= KIB {
        format!("{} KiB", decimal(u128::from(bytes), u128::from(KIB), 10))
    } else {
        format!("{bytes} B")
    }
}

// Whether `used` has reached the threshold share of `total`. A zero total is a
// broken reading, not an idle machine, so it is an error the daemon exits on.
pub fn threshold_exceeded(used: u64, total: u64) -> Result<bool, String> {
    if total == 0 {
        Err("Total memory is 0, cannot calculate usage percentage".to_string())
    } else {
        Ok(u128::from(used) * 100 >= u128::from(total) * u128::from(MEMORY_THRESHOLD_PERCENT))
    }
}

// The process to kill: the largest RSS among those `uid` owns. Processes of
// other users, root included, are never candidates.
pub fn pick_victim(processes: Vec<ProcessInfo>, uid: u32) -> Option<ProcessInfo> {
    processes
        .into_iter()
        .filter(|p| p.uid == uid)
        .max_by_key(|p| p.memory)
}

// `cmdline` cut to `max_chars` characters, the last three of them `...`.
pub fn truncate_cmdline(cmdline: &str, max_chars: usize) -> String {
    if cmdline.chars().count() <= max_chars {
        cmdline.to_string()
    } else {
        let head: String = cmdline.chars().take(max_chars.saturating_sub(3)).collect();
        format!("{head}...")
    }
}

// The journal's form of a victim's command line.
fn shown_cmdline(p: &ProcessInfo) -> String {
    if p.cmdline.is_empty() {
        "(no cmdline)".to_string()
    } else {
        truncate_cmdline(&p.cmdline, CMDLINE_LOG_CHARS)
    }
}

pub fn exceeded_line(used: u64, total: u64) -> String {
    let usage = decimal(u128::from(used) * 100, u128::from(total), 10);
    format!("Memory threshold exceeded ({MEMORY_THRESHOLD_PERCENT}%): used={} / total={} ({usage}%)", format_bytes(used), format_bytes(total))
}

pub fn killed_line(p: &ProcessInfo) -> String {
    let rss = format_bytes(p.memory);
    let cmdline = shown_cmdline(p);
    format!("Killed process name={} pid={} rss={rss} cmdline={cmdline}", p.name, p.pid)
}

pub fn kill_failed_line(p: &ProcessInfo, e: &str) -> String {
    let rss = format_bytes(p.memory);
    format!("Failed to kill pid={} name={} rss={rss}: {e}", p.pid, p.name)
}

pub const NO_VICTIM_LINE: &str = "Memory threshold exceeded but no killable process found";

// What the journal says about one check: nothing when idle; otherwise the
// exceeded line, then the outcome.
pub fn journal(tick: &Tick) -> Vec<Line> {
    match tick {
        Idle => Vec::new(),
        NoVictim(r) => {
            [Info(exceeded_line(r.used, r.total)), Warn(NO_VICTIM_LINE.to_string())].to_vec()
        }
        Killed(r, p) => [Info(exceeded_line(r.used, r.total)), Info(killed_line(p))].to_vec(),
        KillFailed(r, p, e) => {
            [Info(exceeded_line(r.used, r.total)), Warn(kill_failed_line(p, e))].to_vec()
        }
    }
}

#[cfg(test)]
fn proc(pid: u32, uid: u32, memory: u64) -> ProcessInfo {
    ProcessInfo {
        pid,
        uid,
        memory,
        name: "test".to_string(),
        cmdline: "test --flag".to_string(),
    }
}

#[cfg(test)]
mod __vlt_tests {
    use super::*;

    #[test]
    fn format_bytes_picks_the_largest_unit_that_fits() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KiB");
        assert_eq!(format_bytes(2048), "2.0 KiB");
        assert_eq!(format_bytes(3 * MIB), "3.0 MiB");
        assert_eq!(format_bytes(1377468416), "1.28 GiB");
        assert_eq!(format_bytes(64 * GIB), "64.00 GiB");
    }

    #[test]
    fn format_bytes_rounds_half_up() {
        assert_eq!(format_bytes(KIB + 51), "1.0 KiB");
        assert_eq!(format_bytes(KIB + 52), "1.1 KiB");
    }

    #[test]
    fn format_bytes_survives_the_largest_byte_count() {
        assert_eq!(format_bytes(u64::MAX), "17179869184.00 GiB");
    }

    #[test]
    fn the_threshold_is_ninety_percent() {
        assert_eq!(MEMORY_THRESHOLD_PERCENT, 90);
    }

    #[test]
    fn below_the_threshold_is_not_exceeded() {
        assert_eq!(threshold_exceeded(89, 100), Ok(false));
    }

    #[test]
    fn exactly_at_the_threshold_is_exceeded() {
        assert_eq!(threshold_exceeded(90, 100), Ok(true));
        assert_eq!(threshold_exceeded(900, 1000), Ok(true));
    }

    #[test]
    fn one_byte_short_of_the_threshold_is_not_exceeded() {
        assert_eq!(threshold_exceeded(899, 1000), Ok(false));
    }

    #[test]
    fn full_memory_is_exceeded_even_at_u64_scale() {
        assert_eq!(threshold_exceeded(u64::MAX, u64::MAX), Ok(true));
    }

    #[test]
    fn a_zero_total_is_an_error_not_idle() {
        assert!(threshold_exceeded(0, 0).is_err());
    }

    #[test]
    fn the_victim_is_the_largest_process_the_user_owns() {
        let ps = [proc(1, 1000, 10), proc(2, 1000, 300), proc(3, 1000, 20)].to_vec();
        assert_eq!(pick_victim(ps, 1000), Some(proc(2, 1000, 300)));
    }

    #[test]
    fn other_users_processes_are_never_victims_however_large() {
        let ps = [proc(1, 0, 999999), proc(2, 1000, 5), proc(3, 1001, 888888)].to_vec();
        assert_eq!(pick_victim(ps, 1000), Some(proc(2, 1000, 5)));
    }

    #[test]
    fn no_owned_process_means_no_victim() {
        let ps = [proc(1, 0, 999999)].to_vec();
        assert_eq!(pick_victim(ps, 1000), None);
        assert_eq!(pick_victim(Vec::new(), 1000), None);
    }

    #[test]
    fn truncate_cmdline_keeps_a_line_that_fits() {
        assert_eq!(truncate_cmdline("short", 10), "short");
        assert_eq!(truncate_cmdline("abcdefghij", 10), "abcdefghij");
    }

    #[test]
    fn truncate_cmdline_cuts_to_the_limit_ellipsis_included() {
        assert_eq!(truncate_cmdline("abcdefghijkl", 10), "abcdefg...");
    }

    #[test]
    fn truncate_cmdline_counts_characters_not_bytes() {
        assert_eq!(truncate_cmdline("ééééééééééé", 10), "ééééééé...");
    }

    #[test]
    fn the_exceeded_line_names_threshold_usage_and_share() {
        assert_eq!(exceeded_line(934 * MIB, 1000 * MIB), "Memory threshold exceeded (90%): used=934.0 MiB / total=1000.0 MiB (93.4%)");
    }

    #[test]
    fn the_killed_line_carries_identity_size_and_command() {
        let p = ProcessInfo {
            pid: 42,
            uid: 1000,
            memory: 2 * GIB,
            name: "hog".to_string(),
            cmdline: "hog --eat".to_string(),
        };
        assert_eq!(killed_line(&p), "Killed process name=hog pid=42 rss=2.00 GiB cmdline=hog --eat");
    }

    #[test]
    fn an_empty_command_line_is_logged_as_such() {
        let p = ProcessInfo {
            pid: 7,
            uid: 1000,
            memory: 0,
            name: "z".to_string(),
            cmdline: String::new(),
        };
        assert_eq!(killed_line(&p), "Killed process name=z pid=7 rss=0 B cmdline=(no cmdline)");
    }

    #[test]
    fn a_long_command_line_is_truncated_in_the_log() {
        let p = ProcessInfo {
            pid: 7,
            uid: 1000,
            memory: 0,
            name: "z".to_string(),
            cmdline: "x".repeat(300),
        };
        let line = killed_line(&p);
        assert_eq!(line.chars().count(), "Killed process name=z pid=7 rss=0 B cmdline=".len() + CMDLINE_LOG_CHARS);
    }

    #[test]
    fn the_kill_failure_line_carries_the_error() {
        let p = ProcessInfo {
            pid: 9,
            uid: 1000,
            memory: KIB,
            name: "y".to_string(),
            cmdline: String::new(),
        };
        assert_eq!(kill_failed_line(&p, "denied"), "Failed to kill pid=9 name=y rss=1.0 KiB: denied");
    }

    #[test]
    fn the_exceeded_line_survives_a_zero_total() {
        assert_eq!(exceeded_line(0, 0), "Memory threshold exceeded (90%): used=0 B / total=0 B (0.0%)");
    }

    #[test]
    fn an_idle_check_writes_nothing() {
        assert_eq!(journal(&Idle), Vec::new());
    }

    #[test]
    fn a_kill_is_logged_after_the_exceeded_line() {
        let r = Reading {
            used: 95,
            total: 100,
        };
        let p = proc(42, 1000, 2 * GIB);
        assert_eq!(journal(&Killed(r, p.clone())), [Info(exceeded_line(95, 100)), Info(killed_line(&p))].to_vec());
    }

    #[test]
    fn a_failed_kill_and_a_missing_victim_are_warnings() {
        let r = Reading {
            used: 95,
            total: 100,
        };
        let p = proc(42, 1000, KIB);
        assert_eq!(journal(&KillFailed(r, p.clone(), "denied".to_string())), [Info(exceeded_line(95, 100)), Warn(kill_failed_line(&p, "denied"))].to_vec());
        assert_eq!(journal(&NoVictim(r)), [Info(exceeded_line(95, 100)), Warn(NO_VICTIM_LINE.to_string())].to_vec());
    }
}
