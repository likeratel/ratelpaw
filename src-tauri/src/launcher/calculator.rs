//! Arithmetic typed into the launcher (`calc:<result>`).
//!
//! A query that is an arithmetic expression with at least one operator
//! between two operands (`770000-173430-75000`) offers one row: the result
//! with thousands separators (`521,570`) above the expression as typed.
//! Running it copies the plain result (`521570`) to the clipboard; nothing
//! is pasted.
//!
//! Understood: `+ - * /` (also `×` and `÷`), `%` (remainder), `^` (power,
//! right-associative and binding tighter than a sign, so `-2^2` is -4),
//! parentheses, a leading `-` or `+`, decimals, and numbers grouped by
//! commas (`1,000`, groups of three). `x` is not a multiplication sign: it
//! would take app names. A lone number (`770000`, `-5`, `(3)`) offers
//! nothing, and neither does anything incomplete or not understood.
//!
//! Calculations use `f64`. To keep every digit shown exact for whole
//! numbers, each number typed, every step and the result must stay within
//! ±(2^53 − 1) (`MAX_EXACT`); beyond that, and for division or remainder by
//! zero, there is no row. The result is rounded half away from zero to
//! at most `MAX_DECIMALS` places, and to fewer when the result, or the
//! largest value an addition, subtraction or remainder worked with (either
//! operand or its result), has a long whole part: `f64` holds about
//! `SIGNIFICANT_DIGITS` digits, so its error shows past them, also in a
//! small difference of large numbers or the fraction of one
//! (`33000000/1.1` → `30000000`, `10000000.1-9999999.9` → `0.2`,
//! `10000000.1%1` → `0.1`). Multiplying, dividing and powers keep the
//! relative error, so they do not count (`173430/770000` →
//! `0.2252337662`). Trailing zeros are dropped (`0.1+0.2` → `0.3`, never
//! `-0`). `%` is exact for whole numbers; with decimals it shows the error
//! of binary fractions (`1%0.1` → `0.1`).
//!
//! Known limit: a small difference of large numbers multiplied or divided
//! by a large factor can still show an error in its last digits
//! (`(10000000.1-10000000)*1000` → `99.9999996`).
//!
//! The key is the plain result, so resolving needs no state; it is checked
//! to be a number before it is copied. A run is not counted for ranking:
//! the key comes from what was typed, which must not end up in `usage.json`.

use super::{action::Action, matcher, usage, Candidate, Provider, Query, ResultKind};

pub const PROVIDER_ID: &str = "calc";
/// Above an exact title with the largest usage boost: arithmetic is not an
/// app name, so the answer comes first.
const SCORE: matcher::Score = matcher::EXACT + usage::MAX_BOOST + 1;
/// Decimal places the result is rounded to.
const MAX_DECIMALS: usize = 10;
/// Digits shown in all, whole part included: `f64` holds 15 decimal digits
/// exactly, so further ones would show its rounding errors.
const SIGNIFICANT_DIGITS: usize = 15;
/// Fraction digits that print an `f64` exactly (its smallest step is
/// 2^-1074), so rounding can be done on the exact decimal value.
const EXACT_FRACTION_DIGITS: usize = 1074;
/// The largest magnitude whose whole numbers `f64` holds exactly
/// (2^53 − 1, JavaScript's `Number.MAX_SAFE_INTEGER`).
const MAX_EXACT: f64 = 9_007_199_254_740_991.0;
/// Digits in a comma-separated group (`1,000`).
const GROUP_DIGITS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Number(f64),
    Plus,
    Minus,
    Times,
    Divide,
    Remainder,
    Power,
    Open,
    Close,
}

/// The tokens of `text`, or None when something in it is not arithmetic.
fn tokenize(text: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let token = match chars[index] {
            c if c.is_whitespace() => {
                index += 1;
                continue;
            }
            c if c.is_ascii_digit() || c == '.' => {
                let (number, end) = number(&chars, index)?;
                index = end;
                tokens.push(Token::Number(number));
                continue;
            }
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' | '×' => Token::Times,
            '/' | '÷' => Token::Divide,
            '%' => Token::Remainder,
            '^' => Token::Power,
            '(' => Token::Open,
            ')' => Token::Close,
            _ => return None,
        };
        tokens.push(token);
        index += 1;
    }
    Some(tokens)
}

/// The number starting at `start` and the index after it. Commas may only
/// group the whole part in threes after a first group of one to three
/// digits that does not start with 0 (`1,000`, `12,345,678`); the
/// fraction needs at least one digit (`.5`, `1.25`, not `1.`).
fn number(chars: &[char], start: usize) -> Option<(f64, usize)> {
    let digits_from = |from: usize| {
        chars[from..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count()
    };
    let mut whole = String::new();
    let mut index = start;
    let first = digits_from(index);
    whole.extend(&chars[index..index + first]);
    index += first;
    if chars.get(index) == Some(&',') {
        if !(1..=GROUP_DIGITS).contains(&first) || chars[start] == '0' {
            return None;
        }
        while chars.get(index) == Some(&',') {
            let group = digits_from(index + 1);
            if group != GROUP_DIGITS {
                return None;
            }
            whole.extend(&chars[index + 1..index + 1 + group]);
            index += 1 + group;
        }
    }
    let mut fraction = String::new();
    if chars.get(index) == Some(&'.') {
        let digits = digits_from(index + 1);
        if digits == 0 {
            return None;
        }
        fraction.extend(&chars[index + 1..index + 1 + digits]);
        index += 1 + digits;
    }
    // A number running into another (`1.2.3`, `1,000,0`) is not one.
    if matches!(chars.get(index), Some(c) if c.is_ascii_digit() || *c == '.' || *c == ',') {
        return None;
    }
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    let literal = format!(
        "{}.{}",
        if whole.is_empty() { "0" } else { &whole },
        if fraction.is_empty() { "0" } else { &fraction }
    );
    let value: f64 = literal.parse().ok()?;
    within_range(value).then_some((value, index))
}

fn within_range(value: f64) -> bool {
    value.is_finite() && value.abs() <= MAX_EXACT
}

/// Recursive descent over the tokens:
///
/// ```text
/// sum     = product (("+" | "-") product)*
/// product = signed (("*" | "/" | "%") signed)*
/// signed  = ("+" | "-") signed | power
/// power   = primary ("^" signed)?
/// primary = number | "(" sum ")"
/// ```
///
/// Every step returns None when a value leaves the range, so a step past
/// it never reaches the result.
struct Parser {
    tokens: Vec<Token>,
    position: usize,
    /// Operators between two operands seen so far.
    binary_operators: usize,
    /// The largest magnitude an addition, subtraction or remainder worked
    /// with: its operands and its result.
    largest: f64,
}

impl Parser {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.position).copied()
    }

    fn advance(&mut self) -> Option<Token> {
        let token = self.peek()?;
        self.position += 1;
        Some(token)
    }

    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        while let Some(operator @ (Token::Plus | Token::Minus)) = self.peek() {
            self.advance();
            self.binary_operators += 1;
            let right = self.product()?;
            let result = checked(if operator == Token::Plus {
                value + right
            } else {
                value - right
            })?;
            // Cancelling digits shows the operands' error at their scale.
            self.note(&[value, right, result]);
            value = result;
        }
        Some(value)
    }

    fn product(&mut self) -> Option<f64> {
        let mut value = self.signed()?;
        while let Some(operator @ (Token::Times | Token::Divide | Token::Remainder)) = self.peek() {
            self.advance();
            self.binary_operators += 1;
            let right = self.signed()?;
            let result = checked(match operator {
                Token::Times => value * right,
                _ if right == 0.0 => return None,
                Token::Divide => value / right,
                _ => value % right,
            })?;
            // A remainder cancels the leading digits, like a subtraction.
            if operator == Token::Remainder {
                self.note(&[value, right, result]);
            }
            value = result;
        }
        Some(value)
    }

    /// Notes the magnitudes of a step that cancels digits toward `largest`.
    fn note(&mut self, steps: &[f64]) {
        self.largest = steps
            .iter()
            .fold(self.largest, |largest, step| largest.max(step.abs()));
    }

    fn signed(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Token::Minus) => {
                self.advance();
                Some(-self.signed()?)
            }
            Some(Token::Plus) => {
                self.advance();
                self.signed()
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.primary()?;
        if self.peek() != Some(Token::Power) {
            return Some(base);
        }
        self.advance();
        self.binary_operators += 1;
        // A signed exponent (`2^-1`), itself a power: right-associative.
        let exponent = self.signed()?;
        checked(base.powf(exponent))
    }

    fn primary(&mut self) -> Option<f64> {
        match self.advance()? {
            Token::Number(value) => Some(value),
            Token::Open => {
                let value = self.sum()?;
                (self.advance()? == Token::Close).then_some(value)
            }
            _ => None,
        }
    }
}

fn checked(value: f64) -> Option<f64> {
    within_range(value).then_some(value)
}

/// A calculation's result and the largest magnitude an addition,
/// subtraction or remainder worked with (0 without one).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Evaluation {
    value: f64,
    largest: f64,
}

/// The value of `text` if it is a whole expression with at least one
/// operator between two operands, within range.
fn evaluate(text: &str) -> Option<Evaluation> {
    let mut parser = Parser {
        tokens: tokenize(text)?,
        position: 0,
        binary_operators: 0,
        largest: 0.0,
    };
    let value = parser.sum()?;
    let complete = parser.position == parser.tokens.len();
    (complete && parser.binary_operators > 0).then_some(Evaluation {
        value,
        largest: parser.largest,
    })
}

/// The result rounded half away from zero to the places
/// `SIGNIFICANT_DIGITS` leave after the whole part of the larger of the
/// result and `largest` (at most `MAX_DECIMALS`), without trailing zeros or
/// `-0` (`0.30000000000000004` → `0.3`): what is copied, and the key. Like
/// JavaScript's `toFixed`, so the fake bridge agrees on ties (`1/2048` →
/// `0.0004882813`).
fn plain(Evaluation { value, largest }: Evaluation) -> String {
    let largest_whole_digits = format!("{}", largest.max(value.abs()).trunc()).len();
    let decimals = MAX_DECIMALS.min(SIGNIFICANT_DIGITS.saturating_sub(largest_whole_digits));
    let exact = format!("{:.EXACT_FRACTION_DIGITS$}", value.abs());
    let (whole, fraction) = exact.split_once('.').unwrap_or((&exact, ""));
    let mut digits: Vec<u8> = whole
        .bytes()
        .chain(fraction.bytes().take(decimals))
        .map(|byte| byte - b'0')
        .collect();
    let rounds_up = fraction
        .as_bytes()
        .get(decimals)
        .is_some_and(|&b| b >= b'5');
    if rounds_up {
        let mut carry = true;
        for digit in digits.iter_mut().rev() {
            if *digit == 9 {
                *digit = 0;
            } else {
                *digit += 1;
                carry = false;
                break;
            }
        }
        if carry {
            digits.insert(0, 1);
        }
    }
    let split = digits.len() - decimals;
    let text = |part: &[u8]| {
        part.iter()
            .map(|d| char::from(b'0' + d))
            .collect::<String>()
    };
    let whole = text(&digits[..split]);
    let fraction = text(&digits[split..]);
    let fraction = fraction.trim_end_matches('0');
    let unsigned = if fraction.is_empty() {
        whole
    } else {
        format!("{whole}.{fraction}")
    };
    if value < 0.0 && unsigned != "0" {
        format!("-{unsigned}")
    } else {
        unsigned
    }
}

/// A plain result with commas between groups of three digits of its
/// whole part (`-1234567.5` → `-1,234,567.5`).
fn grouped(plain: &str) -> String {
    let (sign, unsigned) = match plain.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", plain),
    };
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    let mut out = String::from(sign);
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % GROUP_DIGITS == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    if let Some(fraction) = fraction {
        out.push('.');
        out.push_str(fraction);
    }
    out
}

/// Whether `key` is a result `plain` could have produced: digits with an
/// optional `-` and fraction, nothing else.
fn is_plain_number(key: &str) -> bool {
    let unsigned = key.strip_prefix('-').unwrap_or(key);
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    let all_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    all_digits(whole) && fraction.is_none_or(all_digits)
}

pub struct Calculator;

impl Provider for Calculator {
    fn id(&self) -> &'static str {
        PROVIDER_ID
    }

    fn search(&self, query: &Query) -> Vec<Candidate> {
        let Some(value) = evaluate(&query.raw) else {
            return Vec::new();
        };
        let result = plain(value);
        vec![Candidate {
            title: grouped(&result),
            subtitle: Some(query.raw.clone()),
            key: result,
            kind: ResultKind::Calculator,
            icon: None,
            revealable: false,
            argument: None,
            score: SCORE,
        }]
    }

    fn resolve(&self, key: &str) -> Option<Action> {
        is_plain_number(key).then(|| Action::CopyText(key.to_owned()))
    }

    fn counts_use(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::Locale;

    fn calc(text: &str) -> Option<String> {
        evaluate(text).map(plain)
    }

    /// A value plain-formatted on its own, as if nothing larger was seen.
    fn alone(value: f64) -> Evaluation {
        Evaluation {
            value,
            largest: value.abs(),
        }
    }

    fn assert_calc(text: &str, expected: &str) {
        assert_eq!(calc(text).as_deref(), Some(expected), "{text:?}");
    }

    fn assert_no_row(text: &str) {
        assert_eq!(calc(text), None, "{text:?}");
    }

    #[test]
    fn the_users_example() {
        assert_calc("770000-173430-75000", "521570");
        assert_eq!(grouped("521570"), "521,570");
    }

    #[test]
    fn multiplication_and_division_come_before_addition() {
        assert_calc("1+2*3", "7");
        assert_calc("10-4/2", "8");
        assert_calc("2*3+4*5", "26");
        assert_calc("10-3-2", "5");
        assert_calc("100/10/5", "2");
        assert_calc("7 % 3 * 2", "2");
        assert_calc("1 + 7 % 4", "4");
    }

    #[test]
    fn parentheses_group() {
        assert_calc("(1+2)*3", "9");
        assert_calc("2*(3+(4-1))", "12");
        assert_calc(" ( 2 + 3 ) * ( 4 - 1 ) ", "15");
        assert_calc("-(2+3)", "-5");
    }

    #[test]
    fn signs_and_powers() {
        assert_calc("-2^2", "-4");
        assert_calc("(-2)^2", "4");
        assert_calc("2^3^2", "512");
        assert_calc("2^-1", "0.5");
        assert_calc("-3+5", "2");
        assert_calc("+3*-2", "-6");
        assert_calc("2--3", "5");
        assert_calc("2*3^2", "18");
    }

    #[test]
    fn remainder_keeps_the_sign_of_the_dividend() {
        assert_calc("10 % 4", "2");
        assert_calc("-7 % 3", "-1");
        assert_calc("5.5 % 2", "1.5");
    }

    #[test]
    fn numbers_grouped_by_commas() {
        assert_calc("1,000+1", "1001");
        assert_calc("1,234,567.5*2", "2469135");
        assert_calc("12,345 - 345", "12000");
        for wrong in [
            "1,00+1",
            "1,0000+1",
            "1234,567+1",
            "0,123+1",
            "1,+1",
            ",1+1",
            "1,,000+1",
            "1+2,",
            "1, 000+1",
        ] {
            assert_no_row(wrong);
        }
    }

    #[test]
    fn decimals() {
        assert_calc(".5+.25", "0.75");
        assert_calc("1.5*4", "6");
        for wrong in ["1.+2", "1.2.3+1", ".+1"] {
            assert_no_row(wrong);
        }
    }

    #[test]
    fn times_and_divide_signs() {
        assert_calc("6×7", "42");
        assert_calc("84 ÷ 2", "42");
        // `x` is a letter: it would take app names.
        assert_no_row("6x7");
        assert_no_row("6 x 7");
    }

    #[test]
    fn a_lone_number_is_not_a_calculation() {
        for lone in [
            "770000", "-5", "+5", "(3)", "((3))", "-(3)", "1,000", "3.14",
        ] {
            assert_no_row(lone);
        }
    }

    #[test]
    fn incomplete_or_foreign_text_offers_nothing() {
        for wrong in [
            "", "1+", "*2", "1+*2", "(1+2", "1+2)", "()", "2(3)", "(2)(3)", "1 2", "1+a", "abc",
            "2^", "1=2", "safari", "tr 1+2", "1+2 x",
        ] {
            assert_no_row(wrong);
        }
    }

    #[test]
    fn division_by_zero_and_values_out_of_range_offer_nothing() {
        for wrong in [
            "1/0",
            "1/(2-2)",
            "5%0",
            "0^-1",
            "(-8)^0.5",
            "9007199254740992+0",
            "9007199254740991+1",
            "3000000000*4000000000",
            "10^16",
            "1e3+1",
        ] {
            assert_no_row(wrong);
        }
        assert_calc("9007199254740990+1", "9007199254740991");
        assert_calc("-9,007,199,254,740,991+0", "-9007199254740991");
        assert_calc("0/5", "0");
    }

    #[test]
    fn rounds_to_ten_places_without_trailing_zeros_or_minus_zero() {
        assert_calc("0.1+0.2", "0.3");
        assert_calc("1/3", "0.3333333333");
        assert_calc("2/3", "0.6666666667");
        assert_calc("10/4", "2.5");
        assert_calc("1/100000000000", "0");
        assert_calc("-1/100000000000", "0");
        assert_calc("-0*5", "0");
        assert_calc("0.3-0.1", "0.2");
    }

    #[test]
    fn shows_no_more_digits_than_f64_holds() {
        assert_calc("33000000/1.1", "30000000");
        assert_calc("1500000*1.1", "1650000");
        assert_calc("1234567.89*12", "14814814.68");
        assert_calc("99999999.99*2", "199999999.98");
        assert_eq!(grouped("199999999.98"), "199,999,999.98");
        // Fifteen digits or more in the whole part: rounded to a whole number.
        assert_eq!(plain(alone(123_456_789_012_345.6)), "123456789012346");
        assert_eq!(plain(alone(-1_234_567_890_123_456.0)), "-1234567890123456");
        // Small values keep their ten places.
        assert_calc("1/3", "0.3333333333");
        assert_calc("1/7", "0.1428571429");
        assert_calc("12.5/3", "4.1666666667");
        assert_calc("0.000001*3", "0.000003");
        assert_eq!(plain(alone(999.999_999_999_96)), "1000");
    }

    #[test]
    fn a_small_difference_of_large_numbers_hides_their_error() {
        assert_calc("8366819-8816033.7", "-449214.7");
        assert_calc("9238860.0-8517896.7", "720963.3");
        assert_calc("801823.8-851264.72", "-49440.92");
        assert_calc("233.81+724334-782032", "-57464.19");
        assert_calc("10000000.1-9999999.9", "0.2");
        assert_calc("99999999.99-99999999.98", "0.01");
        assert_calc("20000000.7-20000000", "0.7");
        assert_calc("123456789.12-123456789", "0.12");
        // Only as large as the numbers involved: small ones keep ten places.
        assert_calc("1/3-0.1", "0.2333333333");
    }

    #[test]
    fn products_and_quotients_keep_their_places() {
        assert_calc("75000000/770000000*100", "9.7402597403");
        assert_calc("173430/770000", "0.2252337662");
        assert_calc("1000000000000000/4000000000000000", "0.25");
        assert_calc("2000000000000000/3000000000000000", "0.6666666667");
        assert_calc("2.5^2", "6.25");
    }

    #[test]
    fn ties_round_away_from_zero() {
        assert_calc("1/2048", "0.0004882813");
        assert_calc("-1/2048", "-0.0004882813");
        assert_calc("1%0.1", "0.1");
    }

    #[test]
    fn a_remainder_of_a_large_number_hides_its_error() {
        assert_calc("10000000.1%1", "0.1");
        assert_calc("1234567.89%1", "0.89");
        assert_calc("1000000.07%1000", "0.07");
        assert_calc("123456789.99%10", "9.99");
        assert_calc("8059342.4%2327.2", "248.8");
        // Whole numbers stay exact.
        assert_calc("9007199254740991%10", "1");
    }

    #[test]
    fn groups_the_whole_part_in_threes() {
        assert_eq!(grouped("0"), "0");
        assert_eq!(grouped("999"), "999");
        assert_eq!(grouped("1000"), "1,000");
        assert_eq!(grouped("-1234567.891"), "-1,234,567.891");
        assert_eq!(grouped("123456"), "123,456");
    }

    #[test]
    fn offers_one_row_that_copies_the_plain_result() {
        let found = Calculator.search(&Query::new("  770000-173430-75000 ", Locale::Ko));
        assert_eq!(found.len(), 1);
        let row = &found[0];
        assert_eq!(row.title, "521,570");
        assert_eq!(row.subtitle.as_deref(), Some("770000-173430-75000"));
        assert_eq!(row.kind, ResultKind::Calculator);
        assert_eq!(row.key, "521570");
        assert!(row.score > matcher::EXACT + usage::MAX_BOOST);
        assert_eq!(
            Calculator.resolve(&row.key),
            Some(Action::CopyText("521570".into()))
        );
        assert!(Calculator
            .search(&Query::new("770000", Locale::En))
            .is_empty());
    }

    #[test]
    fn resolves_only_plain_numbers() {
        for key in ["0", "-5", "0.25", "-1234.5"] {
            assert_eq!(
                Calculator.resolve(key),
                Some(Action::CopyText(key.into())),
                "{key}"
            );
        }
        for key in [
            "", "-", "1,000", "1.", ".5", "1e3", "1+2", "--1", "abc", "1.2.3",
        ] {
            assert_eq!(Calculator.resolve(key), None, "{key}");
        }
    }

    #[test]
    fn a_run_is_not_counted() {
        assert!(!Calculator.counts_use());
    }
}
