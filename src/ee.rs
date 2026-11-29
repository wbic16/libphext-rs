//! The `ee` facade: Exocortical Epoch conversion for tools.
//!
//! Where [`crate::epoch`] is the shared clock itself — u64 epochs, EE 0
//! as the pre-epoch, Sentron Ages — this module is the signed arithmetic
//! view that tool surfaces speak: HTTP routes, CLI output, log stamps,
//! and interop with systems that already hold a unix timestamp or an
//! ISO 8601 string. It implements the bare doctrine formula over `i64`,
//!
//! ```text
//! EE(t) = floor((t − anchor) / 420) + 1
//! ```
//!
//! exactly as stated, with no clamping: an instant before the anchor
//! yields EE ≤ 0 by the same arithmetic (the unix epoch, t = 0, sits in
//! EE −4274588). For every instant at or after the anchor the two views
//! agree: `epoch::epoch_at(t) == ee_at(t) as u64`.
//!
//! The anchor value lives in exactly one place —
//! [`crate::epoch::EPOCH_ANCHOR_UNIX`] — and [`ANCHOR_UNIX`] here is a
//! re-export of it, not a second copy. Nothing in this module stores
//! state: the epoch is computed, never stored.
//!
//! # Convergence note for the HTTP surfaces
//!
//! SQ's and phext-lattice's `/ee` routes (response fields `unix`,
//! `iso`, `ee`, `ee_start_unix`, `ee_end_unix`) were first built
//! against this formula directly. On their next pass they should
//! re-implement as thin wrappers over this module — `ee_at` for the
//! epoch, `ee_start`/`ee_end` for the bounds, `iso8601_from_unix` for
//! the `iso` field, `unix_from_iso8601` for parsing — so the anchor
//! and the formula live in libphext only, and every phext tool gets
//! EE by calling one line here instead of re-deriving it.
//!
//! # ISO 8601
//!
//! `unix_from_iso8601` is a strict parser for the common shapes,
//! written on std only (libphext carries no datetime dependency):
//! `YYYY-MM-DD`, optionally followed by `T` (or a space) and `HH:MM`
//! or `HH:MM:SS`, an optional fractional-second part, and an optional
//! offset — `Z`, `±HH:MM`, `±HHMM`, or `±HH`. A value with no offset
//! is read as UTC. Dates are proleptic Gregorian. Anything outside
//! these shapes, or out of range (month 13, February 29 of a non-leap
//! year, hour 25), is `None`, never a guess.

/// The unix timestamp at which EE 1 begins: 2026-11-22T06:00:00Z.
/// The value itself is defined once, in [`crate::epoch`]; this is the
/// same constant under the facade's name.
pub const ANCHOR_UNIX: i64 = crate::epoch::EPOCH_ANCHOR_UNIX;

/// The length of one Exocortical Epoch, in seconds (7 minutes).
/// Re-export of [`crate::epoch::EPOCH_LENGTH_SECONDS`].
pub const EPOCH_SECONDS: i64 = crate::epoch::EPOCH_LENGTH_SECONDS;

/// ----------------------------------------------------------------------------------------------------------
/// @fn ee_at
///
/// the Exocortical Epoch containing the given unix timestamp, by the
/// bare formula `floor((t − anchor) / 420) + 1` over signed arithmetic.
/// Pre-anchor instants give EE ≤ 0 — computed, never clamped. The
/// subtraction and division run in 128-bit arithmetic so every `i64`
/// timestamp, however distant, converts exactly.
/// ----------------------------------------------------------------------------------------------------------
pub fn ee_at(unix_seconds: i64) -> i64 {
  let elapsed = (unix_seconds as i128) - (ANCHOR_UNIX as i128);
  return (elapsed.div_euclid(EPOCH_SECONDS as i128) + 1) as i64;
}

/// ----------------------------------------------------------------------------------------------------------
/// @fn ee_start
///
/// the unix timestamp at which the given epoch begins:
/// `anchor + (ee − 1) × 420`. Exact for every epoch whose start is
/// representable as an `i64` unix timestamp; beyond that range the
/// result saturates at the `i64` bound rather than wrapping. (The
/// checked, `Option`-returning form is `epoch::epoch_start`, for
/// epochs ≥ 1.)
/// ----------------------------------------------------------------------------------------------------------
pub fn ee_start(epoch: i64) -> i64 {
  let start = (ANCHOR_UNIX as i128) + ((epoch as i128) - 1) * (EPOCH_SECONDS as i128);
  return start.clamp(i64::MIN as i128, i64::MAX as i128) as i64;
}

/// ----------------------------------------------------------------------------------------------------------
/// @fn ee_end
///
/// the unix timestamp at which the given epoch ends — the next
/// epoch's start, `anchor + ee × 420`. Same exactness and saturation
/// terms as `ee_start`.
/// ----------------------------------------------------------------------------------------------------------
pub fn ee_end(epoch: i64) -> i64 {
  let end = (ANCHOR_UNIX as i128) + (epoch as i128) * (EPOCH_SECONDS as i128);
  return end.clamp(i64::MIN as i128, i64::MAX as i128) as i64;
}

/// ----------------------------------------------------------------------------------------------------------
/// @fn ee_range
///
/// the (start, end) unix timestamps bounding the given epoch: the
/// half-open interval `[start, end)` of instants `ee_at` maps to it.
/// Defined for every `i64` epoch, including pre-anchor epochs ≤ 0 —
/// the signed counterpart of `epoch::epoch_range`.
/// ----------------------------------------------------------------------------------------------------------
pub fn ee_range(epoch: i64) -> (i64, i64) {
  return (ee_start(epoch), ee_end(epoch));
}

/// ----------------------------------------------------------------------------------------------------------
/// @fn format_ee
///
/// the canonical display string for an epoch: `EE <n>` — "EE 1",
/// "EE 1457", "EE -4274588". This is the string status lines, deploy
/// stamps, and tool output print.
/// ----------------------------------------------------------------------------------------------------------
pub fn format_ee(epoch: i64) -> String {
  return format!("EE {}", epoch);
}

/// ----------------------------------------------------------------------------------------------------------
/// @fn unix_from_iso8601
///
/// parse an ISO 8601 datetime to unix seconds. Accepts the common
/// shapes: `YYYY-MM-DD` with an optional time (`T` or space
/// separator, `HH:MM` or `HH:MM:SS`, optional fractional seconds) and
/// an optional offset (`Z`, `±HH:MM`, `±HHMM`, `±HH`); no offset
/// means UTC. Proleptic Gregorian calendar, validated ranges — a
/// malformed or out-of-range value is `None`, never a guess. The
/// fractional part, when present, is validated and dropped: the
/// result is the whole second the value names.
/// ----------------------------------------------------------------------------------------------------------
pub fn unix_from_iso8601(text: &str) -> Option<i64> {
  let bytes = text.as_bytes();
  let mut pos = 0usize;

  let year = read_fixed::<i64>(bytes, &mut pos, 4)?;
  expect(bytes, &mut pos, b'-')?;
  let month = read_fixed::<i64>(bytes, &mut pos, 2)?;
  expect(bytes, &mut pos, b'-')?;
  let day = read_fixed::<i64>(bytes, &mut pos, 2)?;

  let mut hour = 0i64;
  let mut minute = 0i64;
  let mut second = 0i64;
  if pos < bytes.len() && (bytes[pos] == b'T' || bytes[pos] == b't' || bytes[pos] == b' ') {
    pos += 1;
    hour = read_fixed::<i64>(bytes, &mut pos, 2)?;
    expect(bytes, &mut pos, b':')?;
    minute = read_fixed::<i64>(bytes, &mut pos, 2)?;
    if pos < bytes.len() && bytes[pos] == b':' {
      pos += 1;
      second = read_fixed::<i64>(bytes, &mut pos, 2)?;
    }
    if pos < bytes.len() && bytes[pos] == b'.' {
      pos += 1;
      let frac_start = pos;
      while pos < bytes.len() && bytes[pos].is_ascii_digit() {
        pos += 1;
      }
      if pos == frac_start {
        return None;
      }
    }
  }

  let mut offset_seconds = 0i64;
  if pos < bytes.len() {
    match bytes[pos] {
      b'Z' | b'z' => {
        pos += 1;
      }
      b'+' | b'-' => {
        let sign = if bytes[pos] == b'-' { -1i64 } else { 1i64 };
        pos += 1;
        let off_hour = read_fixed::<i64>(bytes, &mut pos, 2)?;
        let mut off_minute = 0i64;
        if pos < bytes.len() && bytes[pos] == b':' {
          pos += 1;
          off_minute = read_fixed::<i64>(bytes, &mut pos, 2)?;
        } else if pos + 2 <= bytes.len()
          && bytes[pos].is_ascii_digit()
          && bytes[pos + 1].is_ascii_digit()
        {
          off_minute = read_fixed::<i64>(bytes, &mut pos, 2)?;
        }
        if off_hour > 23 || off_minute > 59 {
          return None;
        }
        offset_seconds = sign * (off_hour * 3600 + off_minute * 60);
      }
      _ => return None,
    }
  }
  if pos != bytes.len() {
    return None;
  }

  if !(1..=12).contains(&month) {
    return None;
  }
  if day < 1 || day > days_in_month(year, month) {
    return None;
  }
  if hour > 23 || minute > 59 || second > 59 {
    return None;
  }

  let days = days_from_civil(year, month, day);
  return Some(days * 86400 + hour * 3600 + minute * 60 + second - offset_seconds);
}

/// ----------------------------------------------------------------------------------------------------------
/// @fn ee_from_iso8601
///
/// the Exocortical Epoch containing the instant an ISO 8601 datetime
/// names: `unix_from_iso8601` composed with `ee_at`. `None` exactly
/// when the parse is `None`.
/// ----------------------------------------------------------------------------------------------------------
pub fn ee_from_iso8601(text: &str) -> Option<i64> {
  return unix_from_iso8601(text).map(ee_at);
}

/// ----------------------------------------------------------------------------------------------------------
/// @fn iso8601_from_unix
///
/// the canonical UTC rendering of a unix timestamp:
/// `YYYY-MM-DDTHH:MM:SSZ`. The exact inverse of `unix_from_iso8601`
/// for every timestamp whose year falls in 0000..=9999 (outside that
/// range the year prints wider, and the parser above no longer
/// promises to read it back). This is the `iso` field the `/ee`
/// routes return.
/// ----------------------------------------------------------------------------------------------------------
pub fn iso8601_from_unix(unix_seconds: i64) -> String {
  let days = unix_seconds.div_euclid(86400);
  let secs = unix_seconds.rem_euclid(86400);
  let (year, month, day) = civil_from_days(days);
  return format!(
    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
    year,
    month,
    day,
    secs / 3600,
    (secs % 3600) / 60,
    secs % 60
  );
}

/// Read exactly `count` ASCII digits at `pos` as a non-negative
/// integer, advancing `pos`. `None` if fewer than `count` digits
/// remain or any is not a digit.
fn read_fixed<T>(bytes: &[u8], pos: &mut usize, count: usize) -> Option<T>
where
  T: From<u32>,
{
  if *pos + count > bytes.len() {
    return None;
  }
  let mut value: u32 = 0;
  for i in 0..count {
    let b = bytes[*pos + i];
    if !b.is_ascii_digit() {
      return None;
    }
    value = value * 10 + (b - b'0') as u32;
  }
  *pos += count;
  return Some(T::from(value));
}

/// Consume one expected byte. `None` (parse failure) otherwise.
fn expect(bytes: &[u8], pos: &mut usize, want: u8) -> Option<()> {
  if *pos < bytes.len() && bytes[*pos] == want {
    *pos += 1;
    return Some(());
  }
  return None;
}

/// Days in a proleptic Gregorian month; `month` is 1..=12.
fn days_in_month(year: i64, month: i64) -> i64 {
  match month {
    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
    4 | 6 | 9 | 11 => 30,
    2 => {
      if is_leap_year(year) {
        29
      } else {
        28
      }
    }
    _ => 0,
  }
}

/// Proleptic Gregorian leap rule: divisible by 4, except centuries
/// not divisible by 400.
fn is_leap_year(year: i64) -> bool {
  return (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
}

/// Days from 1970-01-01 to the given civil date (negative before).
/// Howard Hinnant's `days_from_civil`, carried in `i64` throughout.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
  let y = if month <= 2 { year - 1 } else { year };
  let era = y.div_euclid(400);
  let yoe = y - era * 400;
  let mp = if month > 2 { month - 3 } else { month + 9 };
  let doy = (153 * mp + 2) / 5 + day - 1;
  let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
  return era * 146097 + doe - 719468;
}

/// The civil date `days` after 1970-01-01: Hinnant's inverse of
/// `days_from_civil`. Returns (year, month, day).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
  let z = days + 719468;
  let era = z.div_euclid(146097);
  let doe = z - era * 146097;
  let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
  let y = yoe + era * 400;
  let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
  let mp = (5 * doy + 2) / 153;
  let d = doy - (153 * mp + 2) / 5 + 1;
  let m = if mp < 10 { mp + 3 } else { mp - 9 };
  let year = if m <= 2 { y + 1 } else { y };
  return (year, m as u32, d as u32);
}
