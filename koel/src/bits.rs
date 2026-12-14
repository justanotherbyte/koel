//! Arbitrary-width unsigned values for constants, reset values and simulation.

use std::fmt;
use std::hash::{Hash, Hasher};

/// An unsigned value of `width` bits, stored as little-endian `u64` words.
///
/// Equality compares values, not widths: `Bits::from_hex("ff") == Bits::from(255u64).zext(512)`.
/// Values built from integers or hex take the smallest width that holds them.
#[derive(Clone)]
pub struct Bits {
    width: usize,
    // Invariant: `width.div_ceil(64)` words, bits at and above `width` are zero.
    words: Vec<u64>,
}

impl Bits {
    /// `width` zero bits.
    pub fn zero(width: usize) -> Bits {
        assert!(width >= 1, "koel: Bits width must be at least 1");
        Bits {
            width,
            words: vec![0; width.div_ceil(64)],
        }
    }

    /// `width` one bits.
    pub fn ones(width: usize) -> Bits {
        let mut b = Bits::zero(width);
        b.words.fill(u64::MAX);
        b.trim_top();
        b
    }

    /// Parse hex digits, most significant first. `_` separators and a `0x` or `0X` prefix are allowed.
    ///
    /// # Panics
    /// Panics on an empty string or a character that is not a hex digit or `_`.
    #[track_caller]
    pub fn from_hex(hex: &str) -> Bits {
        let digits = hex
            .strip_prefix("0x")
            .or_else(|| hex.strip_prefix("0X"))
            .unwrap_or(hex);
        let mut words = Vec::new();
        let mut n = 0;
        for c in digits.chars().rev().filter(|&c| c != '_') {
            let d = c
                .to_digit(16)
                .unwrap_or_else(|| panic!("koel: `{c}` is not a hex digit in {hex:?}"));
            if n % 16 == 0 {
                words.push(0);
            }
            words[n / 16] |= u64::from(d) << (4 * (n % 16));
            n += 1;
        }
        assert!(n > 0, "koel: no hex digits in {hex:?}");
        Bits::from_words(&words)
    }

    /// The value of little-endian `words`, at its smallest width.
    pub fn from_words(words: &[u64]) -> Bits {
        let mut b = Bits {
            width: words.len().max(1) * 64,
            words: words.to_vec(),
        };
        if b.words.is_empty() {
            b.words.push(0);
        }
        b.resize(b.min_width());
        b
    }

    pub fn width(&self) -> usize {
        self.width
    }

    /// Little-endian words. Bits above `width` are zero.
    pub fn words(&self) -> &[u64] {
        &self.words
    }

    /// Bits needed to hold the value (at least 1).
    pub fn min_width(&self) -> usize {
        match self.words.iter().rposition(|&w| w != 0) {
            Some(i) => i * 64 + 64 - self.words[i].leading_zeros() as usize,
            None => 1,
        }
    }

    /// The same value at `width` bits.
    ///
    /// # Panics
    /// Panics if the value needs more than `width` bits.
    #[track_caller]
    pub fn zext(&self, width: usize) -> Bits {
        assert!(
            self.min_width() <= width,
            "koel: {self:#x} needs {} bits, more than {width}",
            self.min_width()
        );
        let mut b = self.clone();
        b.resize(width);
        b
    }

    /// The value as a `u64`, if it fits.
    pub fn to_u64(&self) -> Option<u64> {
        (self.min_width() <= 64).then(|| self.words[0])
    }

    fn resize(&mut self, width: usize) {
        self.width = width.max(1);
        self.words.resize(self.width.div_ceil(64), 0);
        self.trim_top();
    }

    fn trim_top(&mut self) {
        let spare = self.words.len() * 64 - self.width;
        if let Some(top) = self.words.last_mut() {
            *top &= u64::MAX >> spare;
        }
    }

    /// Words up to the highest non-zero one, so equal values compare and hash alike.
    fn significant(&self) -> &[u64] {
        let n = self
            .words
            .iter()
            .rposition(|&w| w != 0)
            .map_or(0, |i| i + 1);
        &self.words[..n]
    }
}

impl PartialEq for Bits {
    fn eq(&self, other: &Bits) -> bool {
        self.significant() == other.significant()
    }
}

impl Eq for Bits {}

impl Hash for Bits {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.significant().hash(state);
    }
}

impl PartialEq<u64> for Bits {
    fn eq(&self, other: &u64) -> bool {
        self.to_u64() == Some(*other)
    }
}

impl PartialEq<Bits> for u64 {
    fn eq(&self, other: &Bits) -> bool {
        other == self
    }
}

impl From<u64> for Bits {
    fn from(v: u64) -> Bits {
        Bits::from_words(&[v])
    }
}

impl From<u128> for Bits {
    fn from(v: u128) -> Bits {
        Bits::from_words(&[v as u64, (v >> 64) as u64])
    }
}

/// Hex digits without leading zeros; `{:#x}` adds `0x`.
impl fmt::LowerHex for Bits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut s = String::new();
        let sig = self.significant();
        match sig.split_last() {
            None => s.push('0'),
            Some((top, rest)) => {
                s = format!("{top:x}");
                for w in rest.iter().rev() {
                    s.push_str(&format!("{w:016x}"));
                }
            }
        }
        f.pad_integral(true, "0x", &s)
    }
}

/// `width'hvalue`, as in Verilog.
impl fmt::Debug for Bits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}'h{:x}", self.width, self)
    }
}

impl fmt::Display for Bits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:#x}")
    }
}

/// A value for `Dut::set` and `reset_to`: `u64`, `Bits` or `&Bits`.
///
/// `u64` is the only integer type, so an unsuffixed literal such as
/// `0x0123_4567_89ab_cdef` is inferred as `u64` rather than `i32`.
pub trait IntoBits {
    fn into_bits(self) -> Bits;
}

impl IntoBits for Bits {
    fn into_bits(self) -> Bits {
        self
    }
}

impl IntoBits for &Bits {
    fn into_bits(self) -> Bits {
        self.clone()
    }
}

impl IntoBits for u64 {
    fn into_bits(self) -> Bits {
        Bits::from(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_are_smallest_that_fit() {
        assert_eq!(Bits::from(0u64).width(), 1);
        assert_eq!(Bits::from(255u64).width(), 8);
        assert_eq!(Bits::from(256u64).width(), 9);
        assert_eq!(Bits::from(u128::MAX).width(), 128);
        assert_eq!(Bits::from_hex("0f").width(), 4);
        assert_eq!(Bits::from_hex("1_0000_0000_0000_0000").width(), 65);
    }

    #[test]
    fn hex_round_trips_across_words() {
        let hex = "dead_beef_0123_4567_89ab_cdef_0000_0001";
        let b = Bits::from_hex(hex);
        assert_eq!(b.words(), [0x89ab_cdef_0000_0001, 0xdead_beef_0123_4567]);
        assert_eq!(format!("{b:x}"), hex.replace('_', ""));
        assert_eq!(format!("{:x}", Bits::zero(512)), "0");
        assert_eq!(format!("{:?}", Bits::from_hex("ff").zext(12)), "12'hff");
    }

    #[test]
    fn equality_ignores_width() {
        let wide = Bits::from_hex("ff").zext(512);
        assert_eq!(wide.width(), 512);
        assert_eq!(wide, Bits::from(255u64));
        assert_eq!(wide, 255);
        assert_ne!(Bits::ones(65), Bits::ones(64));
        assert_eq!(Bits::ones(65).min_width(), 65);
        assert_eq!(Bits::ones(65).to_u64(), None);
    }

    #[test]
    #[should_panic(expected = "needs 9 bits, more than 8")]
    fn zext_rejects_narrowing_a_value() {
        Bits::from(0x1ffu64).zext(8);
    }

    #[test]
    fn edge_cases() {
        assert_eq!(Bits::from_hex("0xFF"), 255);
        assert_eq!(Bits::from_hex("0X_ff_"), 255);
        assert_eq!(Bits::from_hex("0000").width(), 1);
        assert_eq!(Bits::from_words(&[]), Bits::zero(1));
        assert_eq!(Bits::from_words(&[]).width(), 1);
        assert_eq!(Bits::from_words(&[0, 1]).width(), 65);
        assert_eq!(Bits::ones(128), Bits::from(u128::MAX));
        assert_eq!(Bits::ones(64).zext(64).width(), 64);
        assert_eq!(
            format!("{:#x}", Bits::from(u128::MAX)),
            format!("{:#x}", u128::MAX)
        );
        assert_eq!(format!("{:?}", Bits::ones(65)), "65'h1ffffffffffffffff");
        use std::hash::BuildHasher;
        let s = std::collections::hash_map::RandomState::new();
        let (a, b) = (Bits::from(7u64), Bits::from(7u64).zext(300));
        assert_eq!(a, b);
        assert_eq!(s.hash_one(&a), s.hash_one(&b));
    }

    #[test]
    #[should_panic(expected = "no hex digits")]
    fn bare_prefix_rejected() {
        Bits::from_hex("0x_");
    }

    #[test]
    fn literals_infer_as_u64() {
        assert_eq!(0x0123_4567_89ab_cdef.into_bits(), 0x0123_4567_89ab_cdef);
    }
}
