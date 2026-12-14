//! A world's time zone as its calendar's offsets (#8250): `[[world µs, offset µs], ...]` from the zone's rule, the
//! POSIX TZ string a TZif file ends with (`PST8PDT,M3.2.0,M11.1.0`). On a served world world time is the Unix clock,
//! so a world µs is a UTC µs. Only `Mm.w.d` rules are read (every zone in the tz database uses them); a rule this does
//! not read is refused by name, never guessed.

use std::path::Path;

use replica::sky::{DAY_US, days_from_civil};

const HOUR_US: i64 = 3_600_000_000;
/// The last year the offsets are written for, as Eden's table always was.
pub const UNTIL_YEAR: i64 = 2100;
/// New York's rule: the zone of a world whose folder names none (Eden's, as before #8250).
pub const NEW_YORK: &str = "EST5EDT,M3.2.0,M11.1.0";

/// The rule of zone `name` (an IANA name such as `America/Los_Angeles`) from the tz database under `root`: the TZ
/// string after a TZif file's last data (version 2 and later).
pub fn rule_of(root: &Path, name: &str) -> Result<String, String> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('/')
        && name
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c));
    if !ok {
        return Err(format!("time zone {name:?} is not a zone name"));
    }
    let path = root.join(name);
    let bytes = std::fs::read(&path).map_err(|e| format!("time zone {name}: {e}"))?;
    if !bytes.starts_with(b"TZif") || bytes.get(4).is_none_or(|v| *v < b'2') {
        return Err(format!(
            "time zone {name}: not a TZif file of version 2 or later"
        ));
    }
    let text = bytes.strip_suffix(b"\n").unwrap_or(&bytes);
    let start = text.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    let rule = std::str::from_utf8(&text[start..])
        .map_err(|_| format!("time zone {name}: its rule is not text"))?;
    if rule.is_empty() {
        return Err(format!("time zone {name}: the file ends with no rule"));
    }
    Ok(rule.to_owned())
}

/// A rule's offsets from 1970 through `until` (inclusive): the offset in force at world time 0, then each change.
pub fn offsets(rule: &str, until: i64) -> Result<Vec<(i64, i64)>, String> {
    let bad = || format!("time zone rule {rule:?} is not read (Mm.w.d rules only)");
    let mut s = Scan(rule.as_bytes(), 0);
    s.name().ok_or_else(bad)?;
    let std = -s.time().ok_or_else(bad)?;
    if s.done() {
        return Ok(vec![(0, std)]);
    }
    s.name().ok_or_else(bad)?;
    let dst = if s.peek().is_some_and(|c| c != b',') {
        -s.time().ok_or_else(bad)?
    } else {
        std + HOUR_US
    };
    let (Some(on), Some(off)) = (s.change(), s.change()) else {
        return Err(bad());
    };
    if !s.done() {
        return Err(bad());
    }
    // Each change at its local time: the start in standard time, the end in daylight time.
    let year = |y: i64| -> [(i64, i64); 2] {
        let mut v = [(on.at(y) - std, dst), (off.at(y) - dst, std)];
        v.sort_unstable();
        v
    };
    let mut out = vec![(0, year(1969)[1].1)];
    for y in 1970..=until {
        for c in year(y) {
            if c.0 > 0 {
                out.push(c);
            }
        }
    }
    Ok(out)
}

/// A change of a rule: in month `m`, the `w`th (5 the last) weekday `d` (0 Sunday), at `time` µs after local midnight.
#[derive(Clone, Copy)]
struct Change {
    m: i64,
    w: i64,
    d: i64,
    time: i64,
}

impl Change {
    /// Its local µs in year `y`, since 1970-01-01T00:00 local.
    fn at(&self, y: i64) -> i64 {
        let first = days_from_civil(y, self.m, 1);
        let next = if self.m == 12 {
            days_from_civil(y + 1, 1, 1)
        } else {
            days_from_civil(y, self.m + 1, 1)
        };
        // 1970-01-01 was a Thursday (weekday 4).
        let mut day = first + (self.d - (first + 4).rem_euclid(7)).rem_euclid(7) + 7 * (self.w - 1);
        while day >= next {
            day -= 7;
        }
        day * DAY_US + self.time
    }
}

struct Scan<'a>(&'a [u8], usize);

impl Scan<'_> {
    fn peek(&self) -> Option<u8> {
        self.0.get(self.1).copied()
    }
    fn done(&self) -> bool {
        self.1 == self.0.len()
    }
    fn eat(&mut self, c: u8) -> bool {
        let ok = self.peek() == Some(c);
        self.1 += usize::from(ok);
        ok
    }
    /// A zone abbreviation: three or more letters, or `<...>`.
    fn name(&mut self) -> Option<()> {
        if self.eat(b'<') {
            while !self.eat(b'>') {
                self.peek()?;
                self.1 += 1;
            }
            return Some(());
        }
        let from = self.1;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.1 += 1;
        }
        (self.1 - from >= 3).then_some(())
    }
    fn number(&mut self) -> Option<i64> {
        let from = self.1;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.1 += 1;
        }
        std::str::from_utf8(&self.0[from..self.1])
            .ok()?
            .parse()
            .ok()
    }
    /// `[+-]h[:mm[:ss]]`, µs.
    fn time(&mut self) -> Option<i64> {
        let sign = if self.eat(b'-') {
            -1
        } else {
            self.eat(b'+');
            1
        };
        let h = self.number()?;
        let m = if self.eat(b':') { self.number()? } else { 0 };
        let s = if self.eat(b':') { self.number()? } else { 0 };
        (h <= 167 && m < 60 && s < 60).then_some(sign * ((h * 60 + m) * 60 + s) * 1_000_000)
    }
    /// `,Mm.w.d[/time]`.
    fn change(&mut self) -> Option<Change> {
        if !(self.eat(b',') && self.eat(b'M')) {
            return None;
        }
        let m = self.number()?;
        self.eat(b'.').then_some(())?;
        let w = self.number()?;
        self.eat(b'.').then_some(())?;
        let d = self.number()?;
        let time = if self.eat(b'/') {
            self.time()?
        } else {
            2 * HOUR_US
        };
        ((1..=12).contains(&m) && (1..=5).contains(&w) && (0..=6).contains(&d)).then_some(Change {
            m,
            w,
            d,
            time,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eden's table as `serve` wrote it before #8250: New York, standard UTC−5, daylight from 2 AM on March's second
    /// Sunday to 2 AM on November's first.
    fn eden_before() -> Vec<(i64, i64)> {
        const EST_US: i64 = -5 * HOUR_US;
        let sunday = |d: i64, n: i64| d + (7 - (d + 4).rem_euclid(7)) % 7 + 7 * (n - 1);
        let mut offsets = vec![(0, EST_US)];
        for y in 1970..=UNTIL_YEAR {
            let spring = sunday(days_from_civil(y, 3, 1), 2) * DAY_US + 2 * HOUR_US - EST_US;
            let autumn =
                sunday(days_from_civil(y, 11, 1), 1) * DAY_US + 2 * HOUR_US - (EST_US + HOUR_US);
            offsets.push((spring, EST_US + HOUR_US));
            offsets.push((autumn, EST_US));
        }
        offsets
    }

    #[test]
    fn new_yorks_rule_is_edens_table_as_it_was() {
        assert_eq!(offsets(NEW_YORK, UNTIL_YEAR).unwrap(), eden_before());
    }

    #[test]
    fn rules_of_other_zones() {
        let at = |rule: &str, t: i64| {
            let o = offsets(rule, UNTIL_YEAR).unwrap();
            o.iter().take_while(|r| r.0 <= t).last().unwrap().1 / HOUR_US
        };
        let dec14 = days_from_civil(2026, 12, 14) * DAY_US;
        let jul1 = days_from_civil(2026, 7, 1) * DAY_US;
        assert_eq!(at("PST8PDT,M3.2.0,M11.1.0", dec14), -8);
        assert_eq!(at("PST8PDT,M3.2.0,M11.1.0", jul1), -7);
        // Lisbon: the last Sunday of March at 01:00 to the last of October at 02:00.
        assert_eq!(at("WET0WEST,M3.5.0/1,M10.5.0", dec14), 0);
        assert_eq!(at("WET0WEST,M3.5.0/1,M10.5.0", jul1), 1);
        let mar29 = days_from_civil(2026, 3, 29) * DAY_US;
        assert_eq!(at("WET0WEST,M3.5.0/1,M10.5.0", mar29 + HOUR_US - 1), 0);
        assert_eq!(at("WET0WEST,M3.5.0/1,M10.5.0", mar29 + HOUR_US), 1);
        // A southern zone (Sydney) is in daylight time in December, and a zone with none.
        assert_eq!(at("AEST-10AEDT,M10.1.0,M4.1.0/3", dec14), 11);
        assert_eq!(at("AEST-10AEDT,M10.1.0,M4.1.0/3", jul1), 10);
        assert_eq!(
            offsets("<+0530>-5:30", UNTIL_YEAR).unwrap(),
            [(0, 11 * HOUR_US / 2)]
        );
        assert_eq!(at("UTC0", dec14), 0);
        assert!(
            offsets("PST8PDT", UNTIL_YEAR).is_err(),
            "daylight with no rule"
        );
        assert!(
            offsets("EST5EDT,J60,J300", UNTIL_YEAR).is_err(),
            "Julian days are not read"
        );
    }

    #[test]
    fn a_zone_name_is_read_from_the_tz_database_and_never_a_path() {
        let root = Path::new("/usr/share/zoneinfo");
        assert!(rule_of(root, "../etc/passwd").is_err());
        assert!(rule_of(root, "/etc/passwd").is_err());
        if root.join("America/Los_Angeles").is_file() {
            assert_eq!(
                rule_of(root, "America/Los_Angeles").unwrap(),
                "PST8PDT,M3.2.0,M11.1.0"
            );
            assert_eq!(
                rule_of(root, "Europe/Lisbon").unwrap(),
                "WET0WEST,M3.5.0/1,M10.5.0"
            );
        }
    }
}
