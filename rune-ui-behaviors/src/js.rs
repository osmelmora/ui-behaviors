/// `v` as JavaScript's `String(v)` writes it, as vercel's messages print a number: the fewest
/// digits that read back as `v`, with an exponent below 1e-6 and from 1e21 up, and -0 as "0".
pub(crate) fn number(v: f64) -> String {
    if v == 0.0 {
        return "0".to_owned();
    }
    if !v.is_finite() {
        return match v.is_nan() {
            true => "NaN".to_owned(),
            false if v > 0.0 => "Infinity".to_owned(),
            false => "-Infinity".to_owned(),
        };
    }
    let sign = if v < 0.0 { "-" } else { "" };
    let Some((digits, exponent)) = fewest_digits(v.abs()) else {
        return v.to_string();
    };
    let point = exponent + 1;
    let count = digits.len() as i32;
    let body = if count <= point && point <= 21 {
        format!("{digits}{}", "0".repeat((point - count) as usize))
    } else if 0 < point && point <= 21 {
        let (whole, fraction) = digits.split_at(point as usize);
        format!("{whole}.{fraction}")
    } else if -6 < point && point <= 0 {
        format!("0.{}{digits}", "0".repeat(-point as usize))
    } else {
        let (first, rest) = digits.split_at(1);
        let dot = if rest.is_empty() { "" } else { "." };
        let towards = if exponent < 0 { "-" } else { "+" };
        format!("{first}{dot}{rest}e{towards}{}", exponent.abs())
    };
    format!("{sign}{body}")
}

/// The fewest digits that read back as `v`, and the power of ten of the first, as JavaScript
/// picks them. Rust's `{:e}` picks the same, except where `v` lies exactly halfway between two
/// such digits: JavaScript takes the even one there.
fn fewest_digits(v: f64) -> Option<(String, i32)> {
    let shortest = format!("{v:e}");
    let (mantissa, exponent) = shortest.split_once('e')?;
    let (digits, exponent) = (mantissa.replace('.', ""), exponent.parse::<i32>().ok()?);
    let exact = format!("{v:.800e}");
    let (exact, exact_exponent) = exact.split_once('e')?;
    let exact = exact.replace('.', "");
    let (down, rest) = exact.split_at(digits.len());
    let halfway = (rest.strip_prefix('5')).is_some_and(|zeros| zeros.bytes().all(|b| b == b'0'));
    let last = down.bytes().last()? - b'0';
    if exact_exponent.parse::<i32>().ok()? != exponent || !halfway || last == 9 {
        return Some((digits, exponent));
    }
    let even = match last % 2 {
        0 => down.to_owned(),
        _ => format!("{}{}", &down[..down.len() - 1], last + 1),
    };
    let scale = exponent - (even.len() as i32 - 1);
    let reads_back = format!("{even}e{scale}").parse::<f64>() == Ok(v);
    match reads_back && !even.ends_with('0') {
        true => Some((even, exponent)),
        false => Some((digits, exponent)),
    }
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn numbers_read_as_javascripts_string_writes_them() {
        let cases = [
            (0.0, "0"),
            (-0.0, "0"),
            (176.0, "176"),
            (-40.0, "-40"),
            (0.5, "0.5"),
            (72.25, "72.25"),
            (0.1 + 0.2, "0.30000000000000004"),
            (0.000001, "0.000001"),
            (0.0000015, "0.0000015"),
            (0.0000001, "1e-7"),
            (-0.00000015, "-1.5e-7"),
            (1.3877787807814457e-16, "1.3877787807814457e-16"),
            (1e20, "100000000000000000000"),
            (123456789012345680000.0, "123456789012345680000"),
            (1e21, "1e+21"),
            (1.5e300, "1.5e+300"),
            (586785714285714.0 + 0.25, "586785714285714.2"),
            (2f64.powi(-1017), "7.120236347223045e-307"),
            (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
            (5e-324, "5e-324"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "Infinity"),
            (f64::NEG_INFINITY, "-Infinity"),
        ];
        for (v, text) in cases {
            assert_eq!(number(v), text, "{v:?}");
        }
    }
}
