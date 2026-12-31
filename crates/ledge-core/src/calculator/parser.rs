//! Recursive descent parser that computes as it reads. Its depth is bounded.

use super::{CalcError, Number};

const MAX_DEPTH: usize = 48;
const MINUS: &str = "-−";
const PERCENT: f64 = 100.0;
const GROUP_LENGTH: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Plain,
    /// Written as a percentage: `249 + 15%` adds 15% of 249.
    Percent,
}

#[derive(Clone, Copy)]
struct Value {
    number: f64,
    unit: Unit,
}

const fn plain(number: f64) -> Value {
    Value {
        number,
        unit: Unit::Plain,
    }
}

pub(super) struct Parser<'a> {
    rest: &'a str,
    depth: usize,
    previous: Option<Number>,
}

impl<'a> Parser<'a> {
    pub(super) const fn new(input: &'a str, previous: Option<Number>) -> Self {
        Self {
            rest: input,
            depth: 0,
            previous,
        }
    }

    pub(super) fn parse(mut self) -> Result<f64, CalcError> {
        let value = self.sum()?;
        match self.peek() {
            None => Ok(value.number),
            Some(c) => Err(CalcError::Unexpected(c)),
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        self.rest.chars().next()
    }

    /// Reads one character when it is one of `accepted`.
    fn take(&mut self, accepted: &str) -> bool {
        match self.peek() {
            Some(c) if accepted.contains(c) => {
                self.rest = &self.rest[c.len_utf8()..];
                true
            }
            _ => false,
        }
    }

    fn take_word(&mut self, word: &str) -> bool {
        self.peek();
        let Some((start, rest)) = self.rest.split_at_checked(word.len()) else {
            return false;
        };
        let found = start.eq_ignore_ascii_case(word) && !rest.starts_with(char::is_alphanumeric);
        if found {
            self.rest = rest;
        }
        found
    }

    fn sum(&mut self) -> Result<Value, CalcError> {
        let mut total = self.product()?;
        loop {
            let sign = if self.take("+") {
                1.0
            } else if self.take(MINUS) {
                -1.0
            } else {
                return Ok(total);
            };
            total = add(total, sign, self.product()?)?;
        }
    }

    fn product(&mut self) -> Result<Value, CalcError> {
        let mut result = self.signed()?;
        loop {
            let number = if self.take("*×") {
                result.number * self.signed()?.number
            } else if self.take("/÷") {
                divide(result.number, self.signed()?.number)?
            } else if self.take_word("of") {
                self.share_of(result)?
            } else {
                return Ok(result);
            };
            result = finite(number).map(plain)?;
        }
    }

    fn share_of(&mut self, share: Value) -> Result<f64, CalcError> {
        if share.unit != Unit::Percent {
            return Err(CalcError::OfNeedsPercent);
        }
        Ok(share.number * self.signed()?.number)
    }

    fn signed(&mut self) -> Result<Value, CalcError> {
        self.nested(|parser| {
            if parser.take(MINUS) {
                let value = parser.signed()?;
                return Ok(Value {
                    number: -value.number,
                    ..value
                });
            }
            if parser.take("+") {
                return parser.signed();
            }
            parser.power()
        })
    }

    fn power(&mut self) -> Result<Value, CalcError> {
        let base = self.percentage()?;
        if !self.take("^") {
            return Ok(base);
        }
        let exponent = self.signed()?.number;
        if is_zero(base.number) && exponent < 0.0 {
            return Err(CalcError::DivisionByZero);
        }
        finite(base.number.powf(exponent)).map(plain)
    }

    fn percentage(&mut self) -> Result<Value, CalcError> {
        let value = self.operand()?;
        if !self.take("%") {
            return Ok(value);
        }
        Ok(Value {
            number: value.number / PERCENT,
            unit: Unit::Percent,
        })
    }

    fn operand(&mut self) -> Result<Value, CalcError> {
        match self.peek() {
            None => Err(CalcError::Unfinished),
            Some('(') => self.parenthesis(),
            Some('0'..='9' | '.') => self.literal().map(plain),
            Some(_) if self.take_word("ans") => self
                .previous
                .map(|previous| plain(previous.value()))
                .ok_or(CalcError::NoPrevious),
            Some(c) => Err(CalcError::Unexpected(c)),
        }
    }

    fn parenthesis(&mut self) -> Result<Value, CalcError> {
        self.take("(");
        let value = self.nested(Self::sum)?;
        if self.take(")") {
            return Ok(value);
        }
        Err(self
            .peek()
            .map_or(CalcError::Unclosed, CalcError::Unexpected))
    }

    fn literal(&mut self) -> Result<f64, CalcError> {
        let is_part = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',');
        let digits_end = end_of(self.rest, is_part);
        let (digits, after) = self.rest.split_at(digits_end);
        let (exponent, rest) = after.split_at(exponent_length(after));
        let text = format!("{}{exponent}", without_groups(digits)?);
        self.rest = rest;
        let number = text.parse().map_err(|_| CalcError::BadNumber)?;
        finite(number)
    }

    /// Runs `parse` one level deeper, or refuses when the expression is nested too much.
    fn nested(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<Value, CalcError>,
    ) -> Result<Value, CalcError> {
        if self.depth == MAX_DEPTH {
            return Err(CalcError::TooDeep);
        }
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        result
    }
}

const fn is_zero(number: f64) -> bool {
    number.abs() < f64::MIN_POSITIVE
}

const fn finite(number: f64) -> Result<f64, CalcError> {
    if number.is_nan() {
        Err(CalcError::Undefined)
    } else if number.is_infinite() {
        Err(CalcError::TooLarge)
    } else {
        Ok(number)
    }
}

const fn divide(dividend: f64, divisor: f64) -> Result<f64, CalcError> {
    if is_zero(divisor) {
        return Err(CalcError::DivisionByZero);
    }
    Ok(dividend / divisor)
}

fn add(left: Value, sign: f64, right: Value) -> Result<Value, CalcError> {
    let is_share = right.unit == Unit::Percent && left.unit == Unit::Plain;
    let amount = if is_share {
        left.number * right.number
    } else {
        right.number
    };
    let sum = finite(left.number + sign * amount)?;
    // Hides the rounding noise left when two almost equal numbers cancel out.
    let noise = 4.0 * f64::EPSILON * left.number.abs().max(amount.abs());
    Ok(Value {
        number: if sum.abs() < noise { 0.0 } else { sum },
        unit: left.unit,
    })
}

/// Length of the start of `text` made of `accepted` characters.
fn end_of(text: &str, accepted: impl Fn(char) -> bool) -> usize {
    text.find(|c| !accepted(c)).unwrap_or(text.len())
}

/// Length of `e21` or `e-7` at the start of `rest`, or 0.
fn exponent_length(rest: &str) -> usize {
    let Some(signed) = rest.strip_prefix(['e', 'E']) else {
        return 0;
    };
    let unsigned = signed.strip_prefix(['+', '-']).unwrap_or(signed);
    match end_of(unsigned, |c| c.is_ascii_digit()) {
        0 => 0,
        digits => rest.len() - unsigned.len() + digits,
    }
}

/// Removes the commas of `1,234,567`. Any other comma is refused rather than guessed.
fn without_groups(literal: &str) -> Result<String, CalcError> {
    let (whole, decimals) = literal.split_once('.').unwrap_or((literal, ""));
    if let Some((first, groups)) = whole.split_once(',') {
        let is_first_group = (1..=GROUP_LENGTH).contains(&first.len());
        let are_groups = groups.split(',').all(|group| group.len() == GROUP_LENGTH);
        if !is_first_group || !are_groups {
            return Err(CalcError::BadNumber);
        }
    }
    if decimals.contains(',') {
        return Err(CalcError::BadNumber);
    }
    Ok(literal.replace(',', ""))
}
