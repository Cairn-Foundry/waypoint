// Copyright (C) 2026 Benjamin Bonneton and the Cairn Foundry contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Fractional indexing: an order key strictly between two others, so a move rewrites one row only.

const DIGITS: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

fn digit(value: u8) -> usize {
    DIGITS.iter().position(|&d| d == value).unwrap_or(0)
}

/// `a` may be empty, `b` is `None` for "no upper bound"; `a < b` and neither ends with `0`.
fn midpoint(a: &[u8], b: Option<&[u8]>) -> Vec<u8> {
    if let Some(b) = b {
        let mut n = 0;
        while n < b.len() && a.get(n).copied().unwrap_or(b'0') == b[n] {
            n += 1;
        }
        if n > 0 {
            let mut out = b[..n].to_vec();
            out.extend(midpoint(a.get(n..).unwrap_or(&[]), Some(&b[n..])));
            return out;
        }
    }
    let digit_a = a.first().map_or(0, |&d| digit(d));
    let digit_b = b.and_then(|b| b.first()).map_or(DIGITS.len(), |&d| digit(d));
    if digit_b - digit_a > 1 {
        vec![DIGITS[(digit_a + digit_b).div_ceil(2)]]
    } else if let Some(b) = b.filter(|b| b.len() > 1) {
        vec![b[0]]
    } else {
        let mut out = vec![DIGITS[digit_a]];
        out.extend(midpoint(a.get(1..).unwrap_or(&[]), None));
        out
    }
}

/// Whether a key is one `between` could have made: only its digits, never ending with `0`.
pub fn is_valid(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| DIGITS.contains(&b)) && !key.ends_with('0')
}

/// A key that sorts after `before` and before `after`; either bound may be absent.
pub fn between(before: Option<&str>, after: Option<&str>) -> String {
    // A malformed bound (hand-edited data) would break the digit arithmetic and panic inside a write, which
    // poisons the store for every later one: it counts as absent instead.
    let a = before.filter(|k| is_valid(k)).unwrap_or("").as_bytes();
    let b = after.filter(|k| is_valid(k)).map(str::as_bytes);
    // Out-of-order bounds are a caller's mistake; fall back to "after the lower one" rather than panic.
    let b = match b {
        Some(b) if !a.is_empty() && b <= a => None,
        other => other,
    };
    String::from_utf8(midpoint(a, b)).unwrap_or_else(|_| "V".into())
}

/// A key after `last`, to append to a list.
pub fn after(last: Option<&str>) -> String {
    between(last, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_keys_between_their_bounds() {
        let first = between(None, None);
        let second = after(Some(&first));
        assert!(first < second);
        let middle = between(Some(&first), Some(&second));
        assert!(first < middle && middle < second, "{first} {middle} {second}");
        let top = between(None, Some(&first));
        assert!(top < first);
    }

    #[test]
    fn keeps_inserting_between_close_keys() {
        let mut low = between(None, None);
        let high = after(Some(&low));
        for _ in 0..200 {
            let next = between(Some(&low), Some(&high));
            assert!(low < next && next < high, "{low} {next} {high}");
            assert!(!next.ends_with('0'));
            low = next;
        }
    }

    #[test]
    fn appends_a_long_run_in_order() {
        let mut keys = vec![after(None)];
        for _ in 0..500 {
            keys.push(after(keys.last().map(String::as_str)));
        }
        assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn never_panics_on_malformed_bounds() {
        let odd = ["Z", "~", "", "0", "a0", "z", "zzz", "é", "V V", "1", "00001"];
        for low in odd.iter().map(|k| Some(*k)).chain([None]) {
            for high in odd.iter().map(|k| Some(*k)).chain([None]) {
                let key = between(low, high);
                assert!(is_valid(&key), "{low:?} {high:?} gave {key}");
                if let (Some(low), Some(high)) = (low.filter(|k| is_valid(k)), high.filter(|k| is_valid(k)))
                    && low < high
                {
                    assert!(low < key.as_str() && key.as_str() < high, "{low} {key} {high}");
                }
            }
        }
        assert!(!is_valid("~") && !is_valid("V0") && !is_valid("") && is_valid("V"));
    }

    #[test]
    fn survives_reversed_bounds() {
        let key = between(Some("b"), Some("a"));
        assert!(key.as_str() > "b");
    }
}
