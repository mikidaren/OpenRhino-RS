//! Dimensioned arithmetic and derived public-parameter dependency order.
//!
//! A formula is a data expression, not host code. Canonical physical units
//! are metres and radians; public parameter storage units stay authoritative.
//! Literal-only, unitless formulas use their target storage unit. Otherwise
//! addition/subtraction and the final result require matching dimensions.
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct Dimension { length: i32, angle: i32 }
impl Dimension {
    const SCALAR: Self = Self { length: 0, angle: 0 };
    const LENGTH: Self = Self { length: 1, angle: 0 };
    const ANGLE: Self = Self { length: 0, angle: 1 };
    fn product(self, rhs: Self, divide: bool) -> Option<Self> {
        let combine = |a: i32, b: i32| if divide { a.checked_sub(b) } else { a.checked_add(b) };
        Some(Self { length: combine(self.length, rhs.length)?, angle: combine(self.angle, rhs.angle)? })
    }
    fn power(self, exponent: i32) -> Option<Self> {
        Some(Self { length: self.length.checked_mul(exponent)?, angle: self.angle.checked_mul(exponent)? })
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FormulaUnit { factor: f64, dimension: Dimension }
impl FormulaUnit {
    pub(crate) fn named(name: &str) -> Option<Self> {
        let (factor, dimension) = match name {
            "unitless" | "ratio" => (1.0, Dimension::SCALAR),
            "percent" | "%" => (0.01, Dimension::SCALAR),
            "m" => (1.0, Dimension::LENGTH),
            "mm" => (0.001, Dimension::LENGTH),
            "cm" => (0.01, Dimension::LENGTH),
            "km" => (1000.0, Dimension::LENGTH),
            "um" | "µm" | "μm" => (0.000001, Dimension::LENGTH),
            "in" => (0.0254, Dimension::LENGTH),
            "ft" => (0.3048, Dimension::LENGTH),
            "rad" => (1.0, Dimension::ANGLE),
            "deg" | "°" => (std::f64::consts::PI / 180.0, Dimension::ANGLE),
            _ => return None,
        };
        Some(Self { factor, dimension })
    }
    fn quantity(self, value: f64) -> Result<Quantity, &'static str> {
        Quantity::checked(value * self.factor, self.dimension)
    }
}

#[derive(Clone, Copy, Debug)]
struct Quantity { value: f64, dimension: Dimension }
impl Quantity {
    fn checked(value: f64, dimension: Dimension) -> Result<Self, &'static str> {
        if value.is_finite() { Ok(Self { value, dimension }) } else { Err("non-finite result") }
    }
    fn scalar(value: f64) -> Result<Self, &'static str> { Self::checked(value, Dimension::SCALAR) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op { Open, Add, Sub, Mul, Div, Pow, Pos, Neg }
impl Op {
    fn precedence(self) -> u8 { match self { Self::Open => 0, Self::Add | Self::Sub => 1,
        Self::Mul | Self::Div => 2, Self::Pos | Self::Neg => 3, Self::Pow => 4 } }
    fn apply(self, stack: &mut Vec<Quantity>) -> Result<(), &'static str> {
        let rhs = stack.pop().ok_or("missing operand")?;
        if matches!(self, Self::Neg | Self::Pos) {
            stack.push(Quantity::checked(if self == Self::Neg { -rhs.value } else { rhs.value }, rhs.dimension)?);
            return Ok(());
        }
        let lhs = stack.pop().ok_or("missing operand")?;
        let (value, dimension) = match self {
            Self::Add | Self::Sub if lhs.dimension != rhs.dimension => return Err("addition/subtraction requires matching dimensions"),
            Self::Add => (lhs.value + rhs.value, lhs.dimension),
            Self::Sub => (lhs.value - rhs.value, lhs.dimension),
            Self::Mul => (lhs.value * rhs.value, lhs.dimension.product(rhs.dimension, false).ok_or("dimension exponent overflow")?),
            Self::Div if rhs.value == 0.0 => return Err("division by zero"),
            Self::Div => (lhs.value / rhs.value, lhs.dimension.product(rhs.dimension, true).ok_or("dimension exponent overflow")?),
            Self::Pow => {
                if rhs.dimension != Dimension::SCALAR { return Err("exponent must be unitless"); }
                let dimension = if lhs.dimension == Dimension::SCALAR { Dimension::SCALAR } else {
                    if rhs.value.fract() != 0.0 || rhs.value < i32::MIN as f64 || rhs.value > i32::MAX as f64 {
                        return Err("a dimensioned base requires an integer exponent");
                    }
                    lhs.dimension.power(rhs.value as i32).ok_or("dimension exponent overflow")?
                };
                (lhs.value.powf(rhs.value), dimension)
            }
            _ => return Err("unclosed parenthesis"),
        };
        stack.push(Quantity::checked(value, dimension)?);
        Ok(())
    }
}

#[derive(Debug)]
enum Token { Literal(Quantity), Reference(usize), Operator(Op) }
struct Compiled { postfix: Vec<Token>, references: Vec<usize>, reference_spans: Vec<(usize,usize,usize)>, literal_only: bool }
fn blank(source: &str, i: &mut usize) {
    while let Some(c) = source[*i..].chars().next().filter(|c| c.is_whitespace()) { *i += c.len_utf8(); }
}
fn name_start(b: u8) -> bool { b.is_ascii_alphabetic() || b == b'_' }
fn name_continue(b: u8) -> bool { name_start(b) || b.is_ascii_digit() || b == b'.' }
fn compile(source: &str, aliases: &HashMap<&str, usize>) -> Result<Compiled, String> {
    let mut out = Vec::new(); let mut operators = Vec::new(); let mut references = BTreeSet::new();
    let mut literal_only = true; let mut want_value = true; let mut i = 0; let mut reference_spans=Vec::new();
    let bytes = source.as_bytes();
    while i < bytes.len() {
        blank(source, &mut i);
        if i == bytes.len() { break; }
        let b = bytes[i];
        if want_value {
            match b {
                b'+' => { operators.push(Op::Pos); i += 1; }
                b'-' => { operators.push(Op::Neg); i += 1; }
                b'(' => { operators.push(Op::Open); i += 1; }
                b'0'..=b'9' | b'.' => {
                    let start = i;
                    while bytes.get(i).is_some_and(u8::is_ascii_digit) { i += 1; }
                    if bytes.get(i) == Some(&b'.') { i += 1; while bytes.get(i).is_some_and(u8::is_ascii_digit) { i += 1; } }
                    if matches!(bytes.get(i), Some(b'e' | b'E')) {
                        i += 1; if matches!(bytes.get(i), Some(b'+' | b'-')) { i += 1; }
                        while bytes.get(i).is_some_and(u8::is_ascii_digit) { i += 1; }
                    }
                    let number: f64 = source[start..i].parse().map_err(|_| format!("invalid numeric literal at byte {start}"))?;
                    blank(source, &mut i);
                    let unit_start = i;
                    while let Some(c) = source[i..].chars().next().filter(|c| c.is_alphabetic() || matches!(c, '%' | '°')) { i += c.len_utf8(); }
                    let q = if unit_start == i { Quantity::scalar(number) } else {
                        literal_only = false;
                        FormulaUnit::named(&source[unit_start..i]).ok_or_else(|| format!("unknown unit {}", &source[unit_start..i]))?.quantity(number)
                    }.map_err(str::to_owned)?;
                    out.push(Token::Literal(q)); want_value = false;
                }
                b'$' if source[i..].starts_with("${") => {
                    let start = i + 2;
                    let end = source[start..].find('}').map(|v| start + v).ok_or("unclosed public parameter reference")?;
                    let name = &source[start..end];
                    let index = *aliases.get(name).ok_or_else(|| format!("unknown public parameter {name}"))?;
                    reference_spans.push((i,end+1,index)); references.insert(index); out.push(Token::Reference(index)); literal_only = false; want_value = false; i = end + 1;
                }
                b if name_start(b) => {
                    let start = i; i += 1;
                    while bytes.get(i).is_some_and(|&b| name_continue(b)) { i += 1; }
                    let name = &source[start..i];
                    let index = *aliases.get(name).ok_or_else(|| format!("unknown public parameter {name}"))?;
                    reference_spans.push((start,i,index)); references.insert(index); out.push(Token::Reference(index)); literal_only = false; want_value = false;
                }
                _ => return Err(format!("expected a number, parameter or '(' at byte {i}")),
            }
        } else if b == b')' {
            loop {
                let op = operators.pop().ok_or("unmatched closing parenthesis")?;
                if op == Op::Open { break; }
                out.push(Token::Operator(op));
            }
            i += 1;
        } else {
            let op = match b { b'+' => Op::Add, b'-' => Op::Sub, b'*' => Op::Mul, b'/' => Op::Div, b'^' => Op::Pow,
                _ => return Err(format!("expected arithmetic operator at byte {i}")) };
            while let Some(&top) = operators.last() {
                if top.precedence() < op.precedence() || (top.precedence() == op.precedence() && op == Op::Pow) { break; }
                out.push(Token::Operator(operators.pop().unwrap()));
            }
            operators.push(op); want_value = true; i += 1;
        }
    }
    if want_value { return Err("incomplete formula".into()); }
    while let Some(op) = operators.pop() {
        if op == Op::Open { return Err("unclosed parenthesis".into()); }
        out.push(Token::Operator(op));
    }
    Ok(Compiled { postfix: out, references: references.into_iter().collect(), reference_spans, literal_only })
}

// Use the same parsed references as the evaluator, never substitute textual
// substrings or mistake a numeric literal's unit for a parameter alias.
pub(crate) fn rewrite_references(source:&str, aliases:&HashMap<&str,usize>,remap:&HashMap<usize,&str>)->Result<String,String>{
    let expression=compile(source,aliases)?;
    let mut result=String::with_capacity(source.len());
    let mut offset=0;
    for (start,end,index) in expression.reference_spans {
        if let Some(target)=remap.get(&index) {
            if target.is_empty()||target.contains('}') {return Err("invalid copied parameter identity".into());}
            result.push_str(&source[offset..start]);
            result.push_str("${");result.push_str(target);result.push('}');
            offset=end;
        }
    }
    result.push_str(&source[offset..]);
    Ok(result)
}
pub(crate) struct FormulaRow<'a> {
    pub id: &'a str,
    pub key: &'a str,
    pub unit: FormulaUnit,
    pub value: f64,
    pub formula: Option<&'a str>,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FormulaError { pub key: String, pub message: String }
fn failure(row: &FormulaRow<'_>, message: impl Into<String>) -> FormulaError {
    FormulaError { key: row.key.to_owned(), message: message.into() }
}

fn calculate(expression: &Compiled, values: &[Option<Quantity>], unit: FormulaUnit) -> Result<Quantity, String> {
    let mut stack = Vec::new();
    for token in &expression.postfix {
        match token {
            Token::Literal(q) => stack.push(*q),
            Token::Reference(index) => stack.push(values[*index].ok_or("unresolved parameter")?),
            Token::Operator(op) => op.apply(&mut stack)?,
        }
    }
    let [value] = stack.as_slice() else { return Err("invalid formula".into()); };
    if expression.literal_only && value.dimension == Dimension::SCALAR {
        return unit.quantity(value.value).map_err(str::to_owned);
    }
    if value.dimension != unit.dimension { return Err("formula result has a different dimension than its target storage unit".into()); }
    Ok(*value)
}

/// Evaluate all formulas from the same scalar snapshot in dependency order.
/// No caller-owned row is mutated, including on a late dimensional/cycle error.
pub(crate) fn evaluate(rows: &[FormulaRow<'_>]) -> Result<Vec<f64>, FormulaError> {
    let mut aliases = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        for alias in [row.id, row.key] {
            if aliases.insert(alias, i).is_some_and(|prior| prior != i) { return Err(failure(row, format!("ambiguous parameter reference {alias}"))); }
        }
    }
    let mut compiled = Vec::with_capacity(rows.len());
    let mut values = Vec::with_capacity(rows.len());
    let mut results = rows.iter().map(|row| row.value).collect::<Vec<_>>();
    for row in rows {
        compiled.push(row.formula.map(|formula| compile(formula, &aliases)).transpose().map_err(|e| failure(row, e))?);
        values.push(if row.formula.is_none() { Some(row.unit.quantity(row.value).map_err(|e| failure(row, e))?) } else { None });
    }
    let mut need = vec![0usize; rows.len()];
    let mut downstream = vec![Vec::new(); rows.len()];
    let mut ready = BTreeSet::new();
    for (i, expression) in compiled.iter().enumerate() {
        let Some(expression) = expression else { continue; };
        for &reference in &expression.references {
            if compiled[reference].is_some() { need[i] += 1; downstream[reference].push(i); }
        }
        if need[i] == 0 { ready.insert(i); }
    }
    while let Some(index) = ready.pop_first() {
        let row = &rows[index];
        let value = calculate(compiled[index].as_ref().unwrap(), &values, row.unit).map_err(|e| failure(row, e))?;
        let stored = value.value / row.unit.factor;
        if !stored.is_finite() { return Err(failure(row, "non-finite value in target storage unit")); }
        results[index] = stored; values[index] = Some(value);
        for &next in &downstream[index] { need[next] -= 1; if need[next] == 0 { ready.insert(next); } }
    }
    if let Some(start) = need.iter().position(|&count| count != 0) {
        // Follow unresolved dependencies to identify an actual cycle, not all
        // innocent downstream parameters waiting on it.
        let mut path: Vec<usize> = Vec::new(); let mut seen = HashMap::new(); let mut index = start;
        loop {
            if let Some(&begin) = seen.get(&index) {
                let cycle = path[begin..].iter().map(|&i| rows[i].key).chain([rows[index].key]).collect::<Vec<_>>().join(" -> ");
                return Err(failure(&rows[index], format!("cyclic parameter formulas: {cycle}")));
            }
            seen.insert(index, path.len()); path.push(index);
            index = *compiled[index].as_ref().unwrap().references.iter().find(|&&i| need[i] != 0).expect("unresolved formula dependency");
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row<'a>(id: &'a str,key: &'a str,unit: &str,value:f64,formula:Option<&'a str>) -> FormulaRow<'a> {
        FormulaRow{id,key,unit:FormulaUnit::named(unit).unwrap(),value,formula}
    }
    fn near(a:f64,b:f64) { assert!((a-b).abs()<1e-10,"{a} != {b}"); }
    #[test]
    fn dimensions_dependency_order_and_storage_units() {
        let rows=[row("h","building.height","m",999.,Some("2.8m + thickness")),
            row("a","area.factor","ratio",0.,Some("building.height / 1.5m")),
            row("t","thickness","mm",0.,Some("200mm")),row("angle","roof.angle","deg",0.,Some("1rad")),
            row("pct","slope","percent",0.,Some("area.factor * 5%")),row("q","保留尺寸","m",0.,Some("${building.height} + ${thickness}"))];
        let v=evaluate(&rows).unwrap(); for (a,b) in v.into_iter().zip([3.,2.,200.,180./std::f64::consts::PI,10.,3.2]){near(a,b)}
        let inches=[row("x","x","mm",0.,Some("2ft + 3in"))];near(evaluate(&inches).unwrap()[0],685.8);
        near(evaluate(&[row("x","x","percent",0.,Some("20"))]).unwrap()[0],20.);
    }
    #[test]
    fn strict_dimensions_and_diagnostics() {
        for (formula,contains) in [("1m+10deg","matching dimensions"),("1m/1m","different dimension"),("x+1m","unknown public parameter x"),
            ("1m/0","division by zero"),("1e309m","non-finite"),("(1m)^0.5","integer exponent"),("2m^1m","exponent must be unitless"),
            ("1foo","unknown unit foo"),("1m+","incomplete"),("${bad","unclosed public parameter")]{
            let rou=[row("a","height","m",7.,Some(formula))];let err=evaluate(&rou).unwrap_err();assert_eq!(err.key,"height");
            assert!(err.message.contains(contains),"{formula}: {:?}",err);assert_eq!(rou[0].value,7.);
        }
        for (expr,wanted) in [("-2^2",-4.),("2^-2",0.25),("2^3^2",512.),("-(2+3)*4",-20.)]{
            near(evaluate(&[row("a","a","unitless",0.,Some(expr))]).unwrap()[0],wanted);
        }
    }
    #[test]
    fn cycle_reports_actual_members_not_downstream_dependents() {
        let r=[row("down","downstream","m",0.,Some("a+1m")),row("a","a","m",0.,Some("b+1m")),row("b","b","m",0.,Some("a+1m"))];
        let e=evaluate(&r).unwrap_err();assert!(e.message.contains("a -> b -> a"));assert!(!e.message.contains("downstream"));
    }
    #[test]
    fn long_acyclic_formula_chain_does_not_use_call_stack() {
        let names=(0..2048).map(|i|format!("p{i}")).collect::<Vec<_>>();
        let exprs=(0..2048).map(|i|if i==0 {"1m".into()}else{format!("p{}+1m",i-1)}).collect::<Vec<_>>();
        let r=names.iter().zip(&exprs).map(|(name,expr)|row(name,name,"m",0.,Some(expr))).collect::<Vec<_>>();
        assert_eq!(evaluate(&r).unwrap()[2047],2048.);
    }
}#[cfg(test)]
mod rewrite_tests {
    use super::*;
    #[test] fn copied_references_preserve_external_aliases_units_and_literals(){
        let aliases=HashMap::from([("thickness",0),("t-id",0),("thickness2",1),("mm",2),("external",3)]);
        let clone=HashMap::from([(0,"new-id")]);
        let out=rewrite_references(" 2mm + thickness*2 + ${t-id} + thickness2 + mm + external ",&aliases,&clone).unwrap();
        assert_eq!(out," 2mm + ${new-id}*2 + ${new-id} + thickness2 + mm + external ");
        assert!(rewrite_references("2mm + unknown",&aliases,&clone).is_err());
    }
}
