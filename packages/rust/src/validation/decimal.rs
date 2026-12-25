//! Exact decimal checks for `multiple_of` and `decimal`, as Laravel does them with
//! BigDecimal and a regex: a float remainder says 19.99 is no multiple of 0.01.

use std::sync::LazyLock;

use regex::Regex;

static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*([+-]?)(\d*)(?:\.(\d*))?(?:e([+-]?\d+))?\s*$").expect("number pattern")
});

static PLACES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[+-]?\d*\.?(\d*)$").expect("decimal pattern"));

/// A decimal as an integer and a power-of-ten scale: 19.99 is `(1999, 2)`.
fn parse(text: &str) -> Option<(i128, u32)> {
    let caps = NUMBER.captures(text)?;
    let whole = caps.get(2).map_or("", |m| m.as_str());
    let fraction = caps.get(3).map_or("", |m| m.as_str());
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    let exponent: i64 = caps.get(4).map_or(Ok(0), |m| m.as_str().parse()).ok()?;
    let digits: i128 = format!("{}{whole}{fraction}", &caps[1]).parse().ok()?;
    let scale = i64::try_from(fraction.len()).ok()? - exponent;
    if scale < 0 {
        let factor = 10i128.checked_pow(u32::try_from(-scale).ok()?)?;
        return Some((digits.checked_mul(factor)?, 0));
    }
    Some((digits, u32::try_from(scale).ok()?))
}

/// Laravel's `multiple_of`: `value / step` is a whole number in exact decimals. A zero step,
/// or a number too long to hold exactly, fails.
pub(super) fn is_multiple_of(value: &str, step: f64) -> bool {
    let (Some((x, xs)), Some((y, ys))) = (parse(value), parse(&step.to_string())) else {
        return false;
    };
    if y == 0 {
        return false;
    }
    // x / y = (x * 10^ys) / (y * 10^xs).
    let numerator = 10i128.checked_pow(ys).and_then(|f| x.checked_mul(f));
    let denominator = 10i128.checked_pow(xs).and_then(|f| y.checked_mul(f));
    matches!((numerator, denominator), (Some(n), Some(d)) if n % d == 0)
}

/// Laravel's `decimal:min[,max]`: the digits after the point, counted as written.
pub(super) fn has_places(value: &str, min: usize, max: Option<usize>) -> bool {
    let Some(caps) = PLACES.captures(value) else {
        return false;
    };
    let places = caps.get(1).map_or(0, |m| m.as_str().len());
    match max {
        None => places == min,
        Some(max) => (min..=max).contains(&places),
    }
}
