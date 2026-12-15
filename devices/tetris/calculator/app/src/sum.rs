//! The sum as text (with the signs the keys show: − × ÷), the keys' editing rules, and its value.

const OPERATORS: [char; 4] = ['+', '−', '×', '÷'];

#[derive(Debug, PartialEq)]
pub enum Error {
    DivideByZero,
    Bad,
}

/// The number being typed at the end of `sum` (digits and a point).
fn tail_number(sum: &str) -> &str {
    let start = sum.rfind(|c: char| !(c.is_ascii_digit() || c == '.' || c == 'E')).map_or(0, |i| {
        i + sum[i..].chars().next().unwrap().len_utf8()
    });
    &sum[start..]
}

/// Adds a key's text with the keypad's rules: an operator replaces one before it, one point per number, no
/// leading zeros, a digit after `)` or `%` multiplies.
pub fn push(sum: &mut String, key: &str) {
    let last = sum.chars().last();
    let c = key.chars().next().unwrap_or(' ');
    match c {
        '0'..='9' => {
            if matches!(last, Some(')' | '%')) {
                sum.push('×');
            }
            if tail_number(sum) == "0" {
                sum.pop();
            }
            sum.push(c);
        }
        '.' => {
            let number = tail_number(sum);
            if number.contains('.') || number.contains('E') {
                return;
            }
            if matches!(last, Some(')' | '%')) {
                sum.push('×');
            }
            if tail_number(sum).is_empty() {
                sum.push('0');
            }
            sum.push('.');
        }
        '%' => {
            if matches!(last, Some('0'..='9' | ')')) {
                sum.push('%');
            }
        }
        c if OPERATORS.contains(&c) => match last {
            None | Some('(') => {
                if c == '−' {
                    sum.push(c);
                }
            }
            Some('×' | '÷') if c == '−' => sum.push(c),
            Some(l) if OPERATORS.contains(&l) => {
                sum.pop();
                // "5×−" then +: both go.
                if sum.chars().last().is_some_and(|l| OPERATORS.contains(&l)) {
                    sum.pop();
                }
                if !sum.is_empty() {
                    sum.push(c);
                }
            }
            Some('.') => {
                sum.pop();
                sum.push(c);
            }
            _ => sum.push(c),
        },
        _ => {}
    }
}

/// What the ( ) key adds: `)` while one is open after a number, else `(` (after a number it multiplies).
pub fn paren(sum: &str) -> char {
    let open = sum.matches('(').count() as i32 - sum.matches(')').count() as i32;
    let after_value = matches!(sum.chars().last(), Some('0'..='9' | ')' | '%' | '.'));
    if open > 0 && after_value { ')' } else { '(' }
}

/// The ± key: the number at the end becomes (−number, or back.
pub fn flip_sign(sum: &str) -> String {
    let number = tail_number(sum);
    let head = &sum[..sum.len() - number.len()];
    if let Some(h) = head.strip_suffix("(−") {
        return format!("{h}{number}");
    }
    if head == "−" {
        return number.to_string();
    }
    format!("{head}(−{number}")
}

pub fn has_operator(sum: &str) -> bool {
    sum.chars().skip(1).any(|c| OPERATORS.contains(&c) || c == '%' || c == '(')
}

struct Parser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Parser<'_> {
    /// term (+|− term)*; `a + b%` adds b percent of a.
    fn expr(&mut self) -> Result<f64, Error> {
        let mut value = self.term()?.0;
        while let Some(&c) = self.chars.peek() {
            if c != '+' && c != '−' {
                break;
            }
            self.chars.next();
            let (right, percent) = self.term()?;
            let right = percent.map_or(right, |p| value * p / 100.);
            value = if c == '+' { value + right } else { value - right };
        }
        Ok(value)
    }

    /// factor (×|÷ factor)*, a factor followed by `(` multiplies. The second value is the percent when the
    /// term is one number with %.
    fn term(&mut self) -> Result<(f64, Option<f64>), Error> {
        let (mut value, mut percent) = self.factor()?;
        loop {
            let c = match self.chars.peek() {
                Some(&c @ ('×' | '÷')) => {
                    self.chars.next();
                    c
                }
                Some('(') => '×',
                _ => break,
            };
            let right = self.factor()?.0;
            percent = None;
            if c == '÷' && right == 0. {
                return Err(Error::DivideByZero);
            }
            value = if c == '×' { value * right } else { value / right };
        }
        Ok((value, percent))
    }

    fn factor(&mut self) -> Result<(f64, Option<f64>), Error> {
        if self.chars.peek() == Some(&'−') {
            self.chars.next();
            let (v, p) = self.factor()?;
            return Ok((-v, p.map(|p| -p)));
        }
        let mut value = self.primary()?;
        let mut percent = None;
        while self.chars.peek() == Some(&'%') {
            self.chars.next();
            percent = Some(value);
            value /= 100.;
        }
        Ok((value, percent))
    }

    fn primary(&mut self) -> Result<f64, Error> {
        if self.chars.peek() == Some(&'(') {
            self.chars.next();
            let v = self.expr()?;
            // A missing ) at the end is fine.
            if self.chars.peek() == Some(&')') {
                self.chars.next();
            }
            return Ok(v);
        }
        let mut text = String::new();
        while let Some(&c) = self.chars.peek() {
            let exponent_sign = c == '−' && text.ends_with('E');
            if !(c.is_ascii_digit() || c == '.' || c == 'E' || exponent_sign) {
                break;
            }
            text.push(if exponent_sign { '-' } else { c });
            self.chars.next();
        }
        text.parse().map_err(|_| Error::Bad)
    }
}

/// The value of `sum`; operators or a `(` left at the end are left out, open parentheses closed.
pub fn eval(sum: &str) -> Result<f64, Error> {
    let sum = sum.trim_end_matches(|c: char| OPERATORS.contains(&c) || c == '(' || c == '.');
    if sum.is_empty() {
        return Err(Error::Bad);
    }
    let mut parser = Parser { chars: sum.chars().peekable() };
    let value = parser.expr()?;
    if parser.chars.next().is_some() {
        return Err(Error::Bad);
    }
    if value.is_finite() { Ok(value) } else { Err(Error::Bad) }
}

/// A value as the display shows it: up to 12 digits, no trailing zeros, E for very large or small.
pub fn show(value: f64) -> String {
    if value == 0. {
        return "0".into();
    }
    let a = value.abs();
    let text = if !(1e-9..1e15).contains(&a) {
        let s = format!("{value:.8e}");
        let (mantissa, exponent) = s.split_once('e').unwrap();
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        format!("{mantissa}E{exponent}")
    } else {
        let decimals = (11 - a.log10().floor() as i32).clamp(0, 10) as usize;
        let s = format!("{value:.decimals$}");
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
    };
    let text = text.replace('-', "−");
    if text == "−0" { "0".into() } else { text }
}

pub fn selftest() {
    let typed = |keys: &[&str]| {
        let mut s = String::new();
        for k in keys {
            push(&mut s, k);
        }
        s
    };
    let v = |s: &str| eval(s).map(show);
    assert_eq!(v("1+2×3"), Ok("7".into()));
    assert_eq!(v("(1+2)×3"), Ok("9".into()));
    assert_eq!(v("2(3+4"), Ok("14".into()));
    assert_eq!(v("200+10%"), Ok("220".into()));
    assert_eq!(v("200−10%"), Ok("180".into()));
    assert_eq!(v("50×10%"), Ok("5".into()));
    assert_eq!(v("10%"), Ok("0.1".into()));
    assert_eq!(v("−3×−2"), Ok("6".into()));
    assert_eq!(v("0.1+0.2"), Ok("0.3".into()));
    assert_eq!(v("1÷3"), Ok("0.3333333333".into()));
    assert_eq!(v("2÷3×3"), Ok("2".into()));
    assert_eq!(v("7÷0"), Err(Error::DivideByZero));
    assert_eq!(v("5+"), Ok("5".into()));
    assert_eq!(v("99999999×99999999"), Ok("9.9999998E15".into()));
    assert_eq!(v("1.5E3+1"), Ok("1501".into()));
    assert_eq!(v("1E−12×1"), Ok("1E−12".into()));
    assert_eq!(v("1+(2"), Ok("3".into()));
    assert_eq!(v("1+2)"), Err(Error::Bad));
    assert_eq!(v(""), Err(Error::Bad));
    assert_eq!(show(-0.5), "−0.5");
    assert_eq!(show(1234567.25), "1234567.25");
    assert_eq!(typed(&["5", "+", "×"]), "5×");
    assert_eq!(typed(&["5", "×", "−", "+"]), "5+");
    assert_eq!(typed(&["+", "3"]), "3");
    assert_eq!(typed(&["0", "0", "7"]), "7");
    assert_eq!(typed(&[".", "5", ".", "2"]), "0.52");
    assert_eq!(typed(&["%", "5", "%", "%"]), "5%");
    assert_eq!(paren("5"), '(');
    assert_eq!(paren("(5"), ')');
    assert_eq!(paren("(5+"), '(');
    assert_eq!(flip_sign("5+3"), "5+(−3");
    assert_eq!(flip_sign("5+(−3"), "5+3");
    assert_eq!(flip_sign("−3"), "3");
    assert!(has_operator("5+3") && !has_operator("−5") && !has_operator("12"));
}
