//------------------------------------------------------------------------------------------------------------
// file: test_ee.rs
// purpose: unit tests for the EE conversion facade (ee.rs). The unix/ISO vectors were
//          computed independently of this crate's arithmetic (Python's datetime with
//          explicit UTC offsets, proleptic Gregorian) and pinned here as literals, so
//          the parser and the civil-date math are checked against an outside source —
//          never against themselves. The epoch values follow the doctrine formula
//          EE(t) = floor((t − 1795327200) / 420) + 1 with floor (Euclidean) division,
//          which is what makes pre-anchor instants land at EE ≤ 0 instead of 0.
//------------------------------------------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use crate::ee;
    use crate::epoch;

    #[test]
    fn anchor_is_epoch_1() {
        assert_eq!(ee::ee_at(1795327200), 1);
        assert_eq!(ee::ee_start(1), 1795327200);
        assert_eq!(ee::ee_end(1), 1795327620);
        assert_eq!(ee::ee_range(1), (1795327200, 1795327620));
    }

    #[test]
    fn anchor_boundaries() {
        // last instant of EE 1, first instant of EE 2
        assert_eq!(ee::ee_at(1795327619), 1);
        assert_eq!(ee::ee_at(1795327620), 2);
        assert_eq!(ee::ee_range(2), (1795327620, 1795328040));
    }

    #[test]
    fn pre_anchor_is_computed_never_clamped() {
        // the unix epoch sits in EE -4274588, whose range contains t = 0
        assert_eq!(ee::ee_at(0), -4274588);
        assert_eq!(ee::ee_at(-1), -4274588);
        assert_eq!(ee::ee_range(-4274588), (-180, 240));
        // the instant just before the anchor is EE 0 by the formula
        assert_eq!(ee::ee_at(1795327199), 0);
        assert_eq!(ee::ee_range(0), (1795326780, 1795327200));
    }

    #[test]
    fn range_contains_instant_round_trip() {
        for t in [
            0i64,
            -1,
            1795327199,
            1795327200,
            1795938811,
            951825600,
            -2203891200,
            2147483647,
            -62167219200,
        ] {
            let (start, end) = ee::ee_range(ee::ee_at(t));
            assert!(start <= t && t < end, "t={t} not in [{start}, {end})");
            assert_eq!(end - start, 420);
        }
    }

    #[test]
    fn agrees_with_epoch_module_at_and_after_anchor() {
        for t in [1795327200i64, 1795327619, 1795327620, 1795938811] {
            assert_eq!(epoch::epoch_at(t), ee::ee_at(t) as u64);
        }
        // the anchor lives in exactly one place: ee re-exports it
        assert_eq!(ee::ANCHOR_UNIX, epoch::EPOCH_ANCHOR_UNIX);
        assert_eq!(ee::EPOCH_SECONDS, epoch::EPOCH_LENGTH_SECONDS);
    }

    #[test]
    fn iso_anchor_equivalence() {
        // 2026-11-22 00:00:00 CST is the anchor instant, three ways
        assert_eq!(ee::unix_from_iso8601("2026-11-22T00:00:00-06:00"), Some(1795327200));
        assert_eq!(ee::unix_from_iso8601("2026-11-22T06:00:00Z"), Some(1795327200));
        assert_eq!(ee::unix_from_iso8601("2026-11-22T06:00:00"), Some(1795327200));
        assert_eq!(ee::ee_from_iso8601("2026-11-22T00:00:00-06:00"), Some(1));
    }

    #[test]
    fn iso_pinned_vectors() {
        // (text, unix) — computed with Python datetime, pinned as literals
        let vectors: &[(&str, i64)] = &[
            ("1970-01-01T00:00:00Z", 0),
            ("1969-12-31T23:59:59Z", -1),
            ("2000-02-29T12:00:00Z", 951825600),
            ("1900-03-01T00:00:00Z", -2203891200),
            ("2038-01-19T03:14:07Z", 2147483647),
            ("2026-11-22T00:00:00Z", 1795305600),
            ("2026-11-22", 1795305600),
            ("2026-11-29T01:53:31-06:00", 1795938811),
            ("2024-02-29T00:00:00+05:30", 1709145000),
            ("2024-02-29T00:00:00+0530", 1709145000),
            ("2026-11-22T01:00:00+01:00", 1795305600),
            ("2026-11-22T06:00:00.999Z", 1795327200),
            ("2026-11-22 06:00:00Z", 1795327200),
            ("2026-11-22T06:00Z", 1795327200),
            ("0000-01-01T00:00:00Z", -62167219200),
        ];
        for (text, want) in vectors {
            assert_eq!(ee::unix_from_iso8601(text), Some(*want), "parse {text}");
        }
        assert_eq!(ee::ee_from_iso8601("2026-11-29T01:53:31-06:00"), Some(1457));
        assert_eq!(ee::ee_range(1457), (1795938720, 1795939140));
    }

    #[test]
    fn iso_rejects_malformed_and_out_of_range() {
        for text in [
            "",
            "hello",
            "2026/11/22",
            "2026-13-22T00:00:00Z",
            "2026-11-22T25:00:00Z",
            "2026-11-22T06:60:00Z",
            "2026-02-29T00:00:00Z", // 2026 is not a leap year
            "1900-02-29T00:00:00Z", // century rule: 1900 is not a leap year
            "2026-11-22T06:00:00+24:00",
            "2026-11-22T06:00:00ZZ",
            "2026-11-22T06:00:00.",
            "2026-11-22T",
        ] {
            assert_eq!(ee::unix_from_iso8601(text), None, "must reject {text:?}");
        }
        // ...while the leap days that do exist parse
        assert!(ee::unix_from_iso8601("2000-02-29T00:00:00Z").is_some());
        assert!(ee::unix_from_iso8601("2024-02-29T00:00:00Z").is_some());
    }

    #[test]
    fn iso_rendering_and_round_trip() {
        assert_eq!(ee::iso8601_from_unix(1795327200), "2026-11-22T06:00:00Z");
        assert_eq!(ee::iso8601_from_unix(0), "1970-01-01T00:00:00Z");
        assert_eq!(ee::iso8601_from_unix(-1), "1969-12-31T23:59:59Z");
        assert_eq!(ee::iso8601_from_unix(951825600), "2000-02-29T12:00:00Z");
        for t in [0i64, -1, 1795327200, 1795938811, -2203891200, 2147483647, -62167219200] {
            assert_eq!(ee::unix_from_iso8601(&ee::iso8601_from_unix(t)), Some(t), "round trip {t}");
        }
    }

    #[test]
    fn format_ee_is_canonical() {
        assert_eq!(ee::format_ee(1), "EE 1");
        assert_eq!(ee::format_ee(1457), "EE 1457");
        assert_eq!(ee::format_ee(0), "EE 0");
        assert_eq!(ee::format_ee(-4274588), "EE -4274588");
    }
}
