//! Scalar arithmetic for an authored Expression. No host code, evaluation
//! environment, or recursion: the two stacks follow the size of the literal.

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Open,
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Plus,
    Minus,
}

impl Op {
    fn precedence(self) -> u8 {
        match self {
            Self::Open => 0,
            Self::Add | Self::Sub => 1,
            Self::Mul | Self::Div => 2,
            Self::Plus | Self::Minus => 3,
            Self::Pow => 4,
        }
    }

    fn apply(self, values: &mut Vec<f64>) -> Result<(), String> {
        let b = values.pop().ok_or("missing operand")?;
        let value = match self {
            Self::Plus => b,
            Self::Minus => -b,
            _ => {
                let a = values.pop().ok_or("missing operand")?;
                match self {
                    Self::Add => a + b,
                    Self::Sub => a - b,
                    Self::Mul => a * b,
                    Self::Div if b == 0.0 => return Err("division by zero".into()),
                    Self::Div => a / b,
                    Self::Pow => a.powf(b),
                    _ => return Err("unclosed parenthesis".into()),
                }
            }
        };
        if !value.is_finite() {
            return Err("non-finite arithmetic result".into());
        }
        values.push(value);
        Ok(())
    }
}

fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub(super) fn expression_slots(stored: Option<&str>) -> Result<Vec<String>, String> {
    let slots: Vec<String> = match stored {
        Some(s) => serde_json::from_str(s).map_err(|_| "invalid variable declarations")?,
        None => vec!["x".into(), "y".into()],
    };
    if slots.len() > 2 || slots.iter().any(|s| !valid_name(s)) {
        return Err("expected up to two scalar variable declarations".into());
    }
    if slots.len() == 2 && slots[0].eq_ignore_ascii_case(&slots[1]) {
        return Err("ambiguous case-insensitive variable declarations".into());
    }
    Ok(slots)
}

pub(super) fn evaluate_expression(
    expression: &str,
    slots: &[String],
    mut supply: impl FnMut(usize) -> Result<f64, String>,
) -> Result<f64, String> {
    let mut values = Vec::new();
    let mut ops: Vec<Op> = Vec::new();
    let mut bound = [None; 2];
    let mut operand = true;
    let bytes = expression.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if operand {
            match b {
                b'+' => ops.push(Op::Plus),
                b'-' => ops.push(Op::Minus),
                b'(' => ops.push(Op::Open),
                b'0'..=b'9' | b'.' => {
                    let start = i;
                    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                        i += 1;
                    }
                    if bytes.get(i) == Some(&b'.') {
                        i += 1;
                        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                            i += 1;
                        }
                    }
                    if matches!(bytes.get(i), Some(b'e' | b'E')) {
                        i += 1;
                        if matches!(bytes.get(i), Some(b'+' | b'-')) {
                            i += 1;
                        }
                        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                            i += 1;
                        }
                    }
                    let n: f64 = expression[start..i].parse().map_err(|_| "invalid numeric literal")?;
                    if !n.is_finite() {
                        return Err("non-finite numeric literal".into());
                    }
                    values.push(n);
                    operand = false;
                    continue;
                }
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                    let start = i;
                    i += 1;
                    while bytes.get(i).is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_') {
                        i += 1;
                    }
                    let name = &expression[start..i];
                    let slot = slots.iter().position(|s| s.eq_ignore_ascii_case(name))
                        .ok_or_else(|| format!("unknown variable {name}"))?;
                    let value = match bound[slot] {
                        Some(value) => value,
                        None => {
                            let value = supply(slot)?;
                            if !value.is_finite() {
                                return Err(format!("non-finite value for {name}"));
                            }
                            bound[slot] = Some(value);
                            value
                        }
                    };
                    values.push(value);
                    operand = false;
                    continue;
                }
                _ => return Err(format!("expected a scalar operand at byte {i}")),
            }
        } else if b == b')' {
            loop {
                let op = ops.pop().ok_or("unmatched closing parenthesis")?;
                if op == Op::Open {
                    break;
                }
                op.apply(&mut values)?;
            }
        } else {
            let op = match b {
                b'+' => Op::Add,
                b'-' => Op::Sub,
                b'*' => Op::Mul,
                b'/' => Op::Div,
                b'^' => Op::Pow,
                _ => return Err(format!("expected an arithmetic operator at byte {i}")),
            };
            while let Some(&top) = ops.last() {
                if top.precedence() < op.precedence()
                    || (top.precedence() == op.precedence() && op == Op::Pow)
                {
                    break;
                }
                ops.pop();
                top.apply(&mut values)?;
            }
            ops.push(op);
            operand = true;
        }
        i += 1;
    }
    if operand {
        return Err("incomplete arithmetic expression".into());
    }
    while let Some(op) = ops.pop() {
        if op == Op::Open {
            return Err("unclosed parenthesis".into());
        }
        op.apply(&mut values)?;
    }
    match values.as_slice() {
        [result] => Ok(*result),
        _ => Err("invalid arithmetic expression".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_grouping_and_signed_right_associative_power() {
        let slots = expression_slots(None).unwrap();
        let eval = |expr| evaluate_expression(expr, &slots, |i| [Ok(7.), Err("unwired".into())][i].clone());
        assert_eq!(eval("x - 3 * (2 + 1)").unwrap(), -2.);
        assert_eq!(eval("2^3^2").unwrap(), 512.);
        assert_eq!(eval("-2^2").unwrap(), -4.);
        assert_eq!(eval("10^-2 + .5e+1").unwrap(), 5.01);
        for expr in ["x / 0", "x+y", "x+other", "1e999", "1e308*1e308", "x()", "x.y", "1 2", "1+(", "(1", "1)", "1+()", "x(2)", "."] {
            assert!(eval(expr).is_err(), "{expr}");
        }
        assert!(expression_slots(Some(r#"["R","r"]"#)).is_err());
    }
}
