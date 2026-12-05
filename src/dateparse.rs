use crate::MailParseError;

enum DateParseState {
    Date,
    Month,
    Year,
    Hour,
    Minute,
    Second,
    Timezone,
}

fn days_in_month(month: i64, year: i64) -> i64 {
    match month {
        0 | 2 | 4 | 6 | 7 | 9 | 11 => 31,
        3 | 5 | 8 | 10 => 30,
        1 => {
            if (year % 400) == 0 {
                29
            } else if (year % 100) == 0 {
                28
            } else if (year % 4) == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn seconds_to_date(year: i64, month: i64, day: i64) -> i64 {
    // Days from 1970-01-01 to the first of January of `year`, counted in 400
    // year eras so that any year is exact and the result comes out negative
    // before 1970. RFC 5322 section 3.3 allows any year from 1900 onwards, so
    // dates before the UNIX epoch are valid.
    let previous_year = year - 1;
    let era = previous_year.div_euclid(400);
    let year_of_era = previous_year - era * 400;
    // The first of January is day 306 of the year that starts in March.
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + 306;
    let mut result = 86400 * (era * 146097 + day_of_era - 719468);
    for m in 0..month {
        result += 86400 * days_in_month(m, year)
    }
    result + 86400 * (day - 1)
}

fn apply_timezone(result: i64, tok: &str) -> Result<i64, MailParseError> {
    let (tz, tz_sign) = match tok.parse::<i32>() {
        Ok(v) if !(-2400..=2400).contains(&v) => {
            return Err(MailParseError::Generic("Invalid timezone"));
        }
        Ok(v) if v < 0 => (-v, -1),
        Ok(v) => (v, 1),
        Err(_) => {
            match tok.to_uppercase().as_str() {
                // This list taken from IETF RFC 822
                "UTC" | "UT" | "GMT" | "Z" => (0, 1),
                "EDT" => (400, -1),
                "EST" | "CDT" => (500, -1),
                "CST" | "MDT" => (600, -1),
                "MST" | "PDT" => (700, -1),
                "PST" => (800, -1),
                // Military time zones (RFC 822, RFC 5322).  A-M (except J) are negative offsets, N-Y are positive.  J is not used.
                "A" => (100, -1),
                "B" => (200, -1),
                "C" => (300, -1),
                "D" => (400, -1),
                "E" => (500, -1),
                "F" => (600, -1),
                "G" => (700, -1),
                "H" => (800, -1),
                "I" => (900, -1),
                // "J" is not used
                "K" => (1000, -1),
                "L" => (1100, -1),
                "M" => (1200, -1),
                "N" => (100, 1),
                "O" => (200, 1),
                "P" => (300, 1),
                "Q" => (400, 1),
                "R" => (500, 1),
                "S" => (600, 1),
                "T" => (700, 1),
                "U" => (800, 1),
                "V" => (900, 1),
                "W" => (1000, 1),
                "X" => (1100, 1),
                "Y" => (1200, 1),
                _ => return Err(MailParseError::Generic("Invalid timezone")),
            }
        }
    };
    let tz_hours = tz / 100;
    let tz_mins = tz % 100;
    let tz_delta = (tz_hours * 3600) + (tz_mins * 60);
    if tz_sign < 0 {
        Ok(result + i64::from(tz_delta))
    } else {
        Ok(result - i64::from(tz_delta))
    }
}

/// Convert a date field from an email header into a UNIX epoch timestamp.
/// This function handles the most common formatting of date fields found in
/// email headers. It may fail to parse some of the more creative formattings.
///
/// # Examples
/// ```
///     use mailparse::dateparse;
///     assert_eq!(dateparse("Sun, 02 Oct 2016 07:06:22 -0700 (PDT)").unwrap(), 1475417182);
/// ```
pub fn dateparse(date: &str) -> Result<i64, MailParseError> {
    let mut result = 0;
    let mut month = 0;
    let mut day_of_month = 0;
    let mut state = DateParseState::Date;
    for tok in date.split([' ', '\t', '\r', '\n', ':']) {
        if tok.is_empty() {
            continue;
        }
        match state {
            DateParseState::Date => {
                if let Ok(v) = tok.parse::<u8>() {
                    if !(1..=31).contains(&v) {
                        return Err(MailParseError::Generic("Invalid day"));
                    }
                    day_of_month = v;
                    state = DateParseState::Month;
                };
                continue;
            }
            DateParseState::Month => {
                month = match tok.to_uppercase().as_str() {
                    "JAN" | "JANUARY" => 0,
                    "FEB" | "FEBRUARY" => 1,
                    "MAR" | "MARCH" => 2,
                    "APR" | "APRIL" => 3,
                    "MAY" => 4,
                    "JUN" | "JUNE" => 5,
                    "JUL" | "JULY" => 6,
                    "AUG" | "AUGUST" => 7,
                    "SEP" | "SEPTEMBER" => 8,
                    "OCT" | "OCTOBER" => 9,
                    "NOV" | "NOVEMBER" => 10,
                    "DEC" | "DECEMBER" => 11,
                    _ => return Err(MailParseError::Generic("Unrecognized month")),
                };
                state = DateParseState::Year;
                continue;
            }
            DateParseState::Year => {
                let year = match tok.parse::<u32>() {
                    Ok(v) if v < 70 => 2000 + v,
                    Ok(v) if v < 100 => 1900 + v,
                    Ok(v) if v < 1900 => return Err(MailParseError::Generic("Disallowed year")),
                    Ok(v) => v,
                    Err(_) => return Err(MailParseError::Generic("Invalid year")),
                };
                result =
                    seconds_to_date(i64::from(year), i64::from(month), i64::from(day_of_month));
                state = DateParseState::Hour;
                continue;
            }
            DateParseState::Hour => {
                let hour = match tok.parse::<u8>() {
                    Ok(v) => v,
                    Err(_) => return Err(MailParseError::Generic("Invalid hour")),
                };
                result += 3600 * i64::from(hour);
                state = DateParseState::Minute;
                continue;
            }
            DateParseState::Minute => {
                let minute = match tok.parse::<u8>() {
                    Ok(v) => v,
                    Err(_) => return Err(MailParseError::Generic("Invalid minute")),
                };
                result += 60 * i64::from(minute);
                state = DateParseState::Second;
                continue;
            }
            DateParseState::Second => {
                // RFC 5322 section 3.3: seconds are optional. Only treat a
                // token of one or two ASCII digits as seconds; otherwise this
                // token is the timezone.
                if tok.len() <= 2 && tok.as_bytes().iter().all(u8::is_ascii_digit) {
                    let second = tok
                        .parse::<u8>()
                        .expect("one or two ASCII digits always parse as u8");
                    result += i64::from(second);
                    state = DateParseState::Timezone;
                    continue;
                }
                return apply_timezone(result, tok);
            }
            DateParseState::Timezone => {
                result = apply_timezone(result, tok)?;
                break;
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_dates() {
        assert_eq!(
            dateparse("Sun, 25 Sep 2016 18:36:33 -0400").unwrap(),
            1474842993
        );
        assert_eq!(
            dateparse("Fri, 01 Jan 2100 11:12:13 +0000").unwrap(),
            4102485133
        );
        assert_eq!(
            dateparse("Fri, 31 Dec 2100 00:00:00 +0000").unwrap(),
            4133894400
        );
        assert_eq!(
            dateparse("Fri, 31 Dec 2399 00:00:00 +0000").unwrap(),
            13569379200
        );
        assert_eq!(
            dateparse("Fri, 31 Dec 2400 00:00:00 +0000").unwrap(),
            13601001600
        );
        assert_eq!(dateparse("17 Sep 2016 16:05:38 -1000").unwrap(), 1474164338);
        assert_eq!(
            dateparse("Fri, 30 Nov 2012 20:57:23 GMT").unwrap(),
            1354309043
        );
        assert_eq!(
            dateparse("Fri, 30 Nov 2012 20:57:23 Q").unwrap(),
            1354294643
        );
        assert_eq!(
            dateparse("Fri, 30 Nov 2012 20:57:23 D").unwrap(),
            1354323443
        );

        // RFC 5322 section 3.3: seconds are optional (hour ":" minute [":" second]).
        assert_eq!(
            dateparse("Sat, 14 Dec 1985 11:43:00 +0100").unwrap(),
            503404980
        );
        assert_eq!(
            dateparse("Sat, 14 Dec 1985 11:43 +0100").unwrap(),
            503404980
        );
        assert_eq!(
            dateparse("Sat, 14 Dec 1985 11:43 -0500").unwrap(),
            503426580
        );
        assert_eq!(dateparse("Sat, 14 Dec 1985 11:43 GMT").unwrap(), 503408580);
        // No timezone after minutes: same as before (interpreted as UTC).
        assert_eq!(dateparse("Sat, 14 Dec 1985 11:43").unwrap(), 503408580);

        // RFC 5322 FWS in Date fields can include tabs.
        assert_eq!(
            dateparse("Tue, 12 Aug 2003 05:39:03 -0330").unwrap(),
            1060679343
        );
        assert_eq!(
            dateparse("Tue,\t12 Aug\t2003\t05:39:03\t-0330").unwrap(),
            dateparse("Tue, 12 Aug 2003 05:39:03 -0330").unwrap()
        );

        // Day cannot be zero.
        assert!(dateparse("Wed, 0 Jan 1970 00:00:00 +0000").is_err());

        // Regression test for integer overflow on invalid timezone.
        assert!(dateparse("Thu, 1 Jan 1970 00:00:00 +2147483647").is_err());
    }

    #[test]
    fn parse_dates_before_epoch() {
        // RFC 5322 section 3.3: the year is any numeric year 1900 or later,
        // so dates before the UNIX epoch are valid.
        assert_eq!(dateparse("1 Jan 1900 00:00:00 +0000").unwrap(), -2208988800);
        assert_eq!(dateparse("1 Jan 1950 00:00:00 +0000").unwrap(), -631152000);
        assert_eq!(dateparse("31 Dec 1969 23:59:59 +0000").unwrap(), -1);
        assert!(dateparse("1 Jan 1899 00:00:00 +0000").is_err());
    }
}
