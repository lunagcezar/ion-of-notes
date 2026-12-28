//! Exact decimal numbers for typed number properties, formulas and rollups
//! (spec 581).
//!
//! Values are stored as a signed mantissa scaled by a power of ten with at
//! most nine fractional digits. JSON encoding still emits a JSON number so
//! existing clients can read ordinary values, while deserialization accepts
//! integral or fractional JSON numbers and strings.

use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Maximum supported fractional digits.
pub const MAX_SCALE: u32 = 9;
const SCALE_POWERS: [i128; 10] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
];

/// A fixed-point decimal with exact comparison and decimal arithmetic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Decimal {
    mantissa: i128,
    scale: u32,
}

impl Decimal {
    pub const ZERO: Self = Self {
        mantissa: 0,
        scale: 0,
    };

    /// Construct a normalized decimal from a mantissa and scale.
    pub fn new(mantissa: i128, scale: u32) -> Option<Self> {
        if scale > MAX_SCALE {
            return None;
        }
        Some(Self { mantissa, scale }.normalized())
    }

    /// Parse a decimal string, including optional leading sign, fractional
    /// digits and a base-10 exponent. Values with more than `MAX_SCALE`
    /// fractional digits are rejected so callers never silently lose precision.
    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        if input.is_empty() {
            return None;
        }
        let (mantissa_part, exponent) = match input.find(['e', 'E']) {
            Some(index) => {
                let exp = input[index + 1..].parse::<i32>().ok()?;
                (&input[..index], exp)
            }
            None => (input, 0),
        };
        let (sign, rest) = match mantissa_part.as_bytes().first()? {
            b'-' => (-1i128, &mantissa_part[1..]),
            b'+' => (1i128, &mantissa_part[1..]),
            _ => (1i128, mantissa_part),
        };
        if rest.is_empty() {
            return None;
        }
        let (integer, fraction) = match rest.split_once('.') {
            Some((integer, fraction)) => {
                if fraction.contains('.') {
                    return None;
                }
                (integer, fraction)
            }
            None => (rest, ""),
        };
        if integer.is_empty() && fraction.is_empty() {
            return None;
        }
        if !integer.bytes().all(|byte| byte.is_ascii_digit())
            || !fraction.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        let digits = format!("{integer}{fraction}");
        let mut mantissa = digits.parse::<i128>().ok()? * sign;
        let mut scale = fraction.len() as i32 - exponent;
        if scale < 0 {
            for _ in 0..(-scale) {
                mantissa = mantissa.checked_mul(10)?;
            }
            scale = 0;
        }
        if scale > MAX_SCALE as i32 {
            return None;
        }
        Some(
            Self {
                mantissa,
                scale: scale as u32,
            }
            .normalized(),
        )
    }

    fn factor(current: u32, target: u32) -> Option<i128> {
        let diff = target.checked_sub(current)?;
        SCALE_POWERS.get(diff as usize).copied()
    }

    fn normalized(mut self) -> Self {
        while self.scale > 0 && self.mantissa % 10 == 0 {
            self.mantissa /= 10;
            self.scale -= 1;
        }
        if self.mantissa == 0 {
            self.scale = 0;
        }
        self
    }

    fn aligned(self, other: Self) -> Option<(i128, i128, u32)> {
        let scale = self.scale.max(other.scale);
        let left = self
            .mantissa
            .checked_mul(Self::factor(self.scale, scale)?)?;
        let right = other
            .mantissa
            .checked_mul(Self::factor(other.scale, scale)?)?;
        Some((left, right, scale))
    }

    pub fn is_zero(self) -> bool {
        self.mantissa == 0
    }

    pub fn checked_neg(self) -> Option<Self> {
        Some(Self {
            mantissa: self.mantissa.checked_neg()?,
            scale: self.scale,
        })
    }

    pub fn checked_abs(self) -> Option<Self> {
        Some(Self {
            mantissa: self.mantissa.checked_abs()?,
            scale: self.scale,
        })
    }

    pub fn checked_add(self, other: Self) -> Option<Self> {
        let (left, right, scale) = self.aligned(other)?;
        Some(
            Self {
                mantissa: left.checked_add(right)?,
                scale,
            }
            .normalized(),
        )
    }

    pub fn checked_sub(self, other: Self) -> Option<Self> {
        let (left, right, scale) = self.aligned(other)?;
        Some(
            Self {
                mantissa: left.checked_sub(right)?,
                scale,
            }
            .normalized(),
        )
    }

    pub fn checked_mul(self, other: Self) -> Option<Self> {
        let mantissa = self.mantissa.checked_mul(other.mantissa)?;
        let mut scale = self.scale + other.scale;
        let mut mantissa = mantissa;
        while scale > MAX_SCALE {
            mantissa = mantissa.checked_add(if mantissa < 0 { -5 } else { 5 })?;
            mantissa = mantissa.checked_div(10)?;
            scale -= 1;
        }
        Some(Self { mantissa, scale }.normalized())
    }

    pub fn checked_div(self, other: Self) -> Option<Self> {
        if other.mantissa == 0 {
            return None;
        }
        // (a / 10^sa) / (b / 10^sb) = (a * 10^(sb + precision - sa)) / b / 10^precision
        let scale = MAX_SCALE;
        let shift = scale as i32 + other.scale as i32 - self.scale as i32;
        let mut numerator = self.mantissa;
        let mut denominator = other.mantissa;
        if shift >= 0 {
            for _ in 0..shift {
                numerator = numerator.checked_mul(10)?;
            }
        } else {
            for _ in 0..(-shift) {
                denominator = denominator.checked_mul(10)?;
            }
        }
        let negative = (numerator < 0) != (denominator < 0);
        let numerator = numerator.checked_abs()?;
        let denominator = denominator.checked_abs()?;
        let quotient = numerator / denominator;
        let remainder = numerator % denominator;
        let rounded = if remainder.checked_mul(2)? >= denominator {
            quotient.checked_add(1)?
        } else {
            quotient
        };
        Some(
            Self {
                mantissa: if negative {
                    rounded.checked_neg()?
                } else {
                    rounded
                },
                scale,
            }
            .normalized(),
        )
    }

    pub fn checked_rem(self, other: Self) -> Option<Self> {
        if other.mantissa == 0 {
            return None;
        }
        let (left, right, scale) = self.aligned(other)?;
        Some(
            Self {
                mantissa: left % right,
                scale,
            }
            .normalized(),
        )
    }

    pub fn to_f64(self) -> f64 {
        self.mantissa as f64 / SCALE_POWERS[self.scale as usize] as f64
    }

    pub fn to_i64_trunc(self) -> Option<i64> {
        let divisor = SCALE_POWERS[self.scale as usize];
        i64::try_from(self.mantissa / divisor).ok()
    }

    pub fn round(self) -> Self {
        if self.scale == 0 {
            return self;
        }
        let divisor = SCALE_POWERS[self.scale as usize];
        let negative = self.mantissa < 0;
        let absolute = self.mantissa.unsigned_abs();
        let divisor_u = divisor as u128;
        let mut quotient = absolute / divisor_u;
        let remainder = absolute % divisor_u;
        if remainder * 2 >= divisor_u {
            quotient += 1;
        }
        let mantissa = quotient as i128;
        Self {
            mantissa: if negative { -mantissa } else { mantissa },
            scale: 0,
        }
    }
}

impl From<i64> for Decimal {
    fn from(value: i64) -> Self {
        Self {
            mantissa: i128::from(value),
            scale: 0,
        }
    }
}

impl From<i32> for Decimal {
    fn from(value: i32) -> Self {
        Self::from(i64::from(value))
    }
}

impl FromStr for Decimal {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value).ok_or(())
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let negative = self.mantissa < 0;
        let absolute = self.mantissa.unsigned_abs();
        let divisor = SCALE_POWERS[self.scale as usize] as u128;
        let integer = absolute / divisor;
        let fraction = absolute % divisor;
        if negative {
            write!(formatter, "-")?;
        }
        write!(formatter, "{integer}")?;
        if self.scale > 0 {
            let width = self.scale as usize;
            write!(formatter, ".{fraction:0width$}")?;
        }
        Ok(())
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.aligned(*other) {
            Some((left, right, _)) => left.cmp(&right),
            None => self.to_f64().total_cmp(&other.to_f64()),
        }
    }
}

impl Serialize for Decimal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.scale == 0
            && let Ok(integer) = i64::try_from(self.mantissa)
        {
            return serializer.serialize_i64(integer);
        }
        serializer.serialize_f64(self.to_f64())
    }
}

impl<'de> Deserialize<'de> for Decimal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct DecimalVisitor;
        impl serde::de::Visitor<'_> for DecimalVisitor {
            type Value = Decimal;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a decimal number")
            }

            fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(Decimal::from(value))
            }

            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
                let value =
                    i64::try_from(value).map_err(|_| E::custom("decimal value is out of range"))?;
                Ok(Decimal::from(value))
            }

            fn visit_i128<E: serde::de::Error>(self, value: i128) -> Result<Self::Value, E> {
                Decimal::new(value, 0).ok_or_else(|| E::custom("decimal value is out of range"))
            }

            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
                if !value.is_finite() {
                    return Err(E::custom("decimal value must be finite"));
                }
                Decimal::parse(&value.to_string())
                    .ok_or_else(|| E::custom("decimal value has too many fractional digits"))
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                Decimal::parse(value).ok_or_else(|| E::custom("invalid decimal value"))
            }
        }
        deserializer.deserialize_any(DecimalVisitor)
    }
}
