//! Safe formula expression parser and evaluator for database formulas
//! (spec 582).
//!
//! Expressions are parsed into a small AST and evaluated over typed property
//! values. There is no code execution, filesystem/network access or `eval`:
//! only literals, property references, arithmetic/comparison/logical
//! operators and a fixed function table are accepted.

use std::fmt;

use super::database::DataSource;
use super::decimal::Decimal;
use super::page::Page;
use super::property::{
    DateValue, FormulaResult, PropertyConfig, PropertyType, PropertyValue, resolve_property,
};
use super::rich_text::RichText;

/// Why a formula expression could not be evaluated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormulaError {
    Syntax(String),
    UnknownProperty(String),
    UnknownFunction(String),
    Arity(String),
    Cycle(String),
    DivisionByZero,
    Type(String),
    Message(String),
}

impl fmt::Display for FormulaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FormulaError::Syntax(message) => write!(formatter, "formula syntax error: {message}"),
            FormulaError::UnknownProperty(name) => {
                write!(formatter, "unknown property `{name}`")
            }
            FormulaError::UnknownFunction(name) => {
                write!(formatter, "unknown function `{name}`")
            }
            FormulaError::Arity(message) => write!(formatter, "formula argument error: {message}"),
            FormulaError::Cycle(name) => write!(formatter, "formula cycle at `{name}`"),
            FormulaError::DivisionByZero => write!(formatter, "division by zero"),
            FormulaError::Type(message) => write!(formatter, "formula type error: {message}"),
            FormulaError::Message(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for FormulaError {}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    Empty,
    Number(Decimal),
    Text(String),
    Bool(bool),
    Date(Option<DateValue>),
}

impl Value {
    fn truthy(&self) -> bool {
        match self {
            Value::Empty => false,
            Value::Number(number) => !number.is_zero(),
            Value::Text(text) => !text.is_empty(),
            Value::Bool(value) => *value,
            Value::Date(date) => date.is_some(),
        }
    }

    fn as_number(&self) -> Result<Decimal, FormulaError> {
        match self {
            Value::Number(number) => Ok(*number),
            Value::Empty => Ok(Decimal::ZERO),
            _ => Err(FormulaError::Type("expected a number".to_string())),
        }
    }

    fn as_text(&self) -> String {
        match self {
            Value::Empty => String::new(),
            Value::Number(number) => number.to_string(),
            Value::Text(text) => text.clone(),
            Value::Bool(value) => value.to_string(),
            Value::Date(Some(date)) => date.start.clone(),
            Value::Date(None) => String::new(),
        }
    }

    fn into_result(self) -> FormulaResult {
        match self {
            Value::Number(number) => FormulaResult::Number(Some(number)),
            Value::Text(text) => FormulaResult::String(Some(text)),
            Value::Bool(value) => FormulaResult::Boolean(value),
            Value::Date(date) => FormulaResult::Date(date),
            Value::Empty => FormulaResult::String(None),
        }
    }
}

fn rich_text_plain(values: &[RichText]) -> String {
    values.iter().map(RichText::plain_text).collect()
}

fn value_from_property(value: &PropertyValue) -> Value {
    match value {
        PropertyValue::Title(values) | PropertyValue::RichText(values) => {
            Value::Text(rich_text_plain(values))
        }
        PropertyValue::Number(Some(number)) => Value::Number(*number),
        PropertyValue::Number(None) => Value::Empty,
        PropertyValue::Select(Some(option)) | PropertyValue::Status(Some(option)) => {
            Value::Text(option.name.clone())
        }
        PropertyValue::Select(None) | PropertyValue::Status(None) => Value::Empty,
        PropertyValue::MultiSelect(options) => Value::Text(
            options
                .iter()
                .map(|option| option.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        ),
        PropertyValue::Date(date) => Value::Date(date.clone()),
        PropertyValue::Checkbox(value) => Value::Bool(*value),
        PropertyValue::Url(value)
        | PropertyValue::Email(value)
        | PropertyValue::PhoneNumber(value) => value
            .clone()
            .map(Value::Text)
            .unwrap_or(Value::Empty),
        PropertyValue::People(users) => Value::Text(
            users
                .iter()
                .map(|user| user.id.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        ),
        PropertyValue::Files(files) => Value::Text(
            files
                .iter()
                .map(|file| file.name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        ),
        PropertyValue::Relation(pages) => Value::Text(
            pages
                .iter()
                .map(|page| page.id.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        ),
        PropertyValue::Formula(result) => match result {
            FormulaResult::String(Some(value)) => Value::Text(value.clone()),
            FormulaResult::String(None) => Value::Empty,
            FormulaResult::Number(number) => number.map_or(Value::Empty, Value::Number),
            FormulaResult::Boolean(value) => Value::Bool(*value),
            FormulaResult::Date(date) => Value::Date(date.clone()),
            FormulaResult::Unsupported => Value::Empty,
        },
        PropertyValue::Rollup(result) => match result {
            super::property::RollupResult::Number(number) => {
                number.map_or(Value::Empty, Value::Number)
            }
            super::property::RollupResult::Date(date) => Value::Date(date.clone()),
            super::property::RollupResult::Array(values) => Value::Text(
                values
                    .iter()
                    .map(PropertyValue::display_text)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            super::property::RollupResult::Unsupported => Value::Empty,
        },
        PropertyValue::CreatedTime(value) | PropertyValue::LastEditedTime(value) => {
            Value::Text(value.clone())
        }
        PropertyValue::CreatedBy(user) | PropertyValue::LastEditedBy(user) => {
            Value::Text(user.id.clone())
        }
        PropertyValue::UniqueId { number, prefix } => Value::Text(format!(
            "{}{number}",
            prefix.clone().unwrap_or_default()
        )),
    }
}

#[derive(Debug, Clone)]
enum Expr {
    Number(Decimal),
    Text(String),
    Bool(bool),
    Property(String),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

struct Parser<'a> {
    input: &'a str,
    position: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, position: 0 }
    }

    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.peek_char() {
            if ch.is_whitespace() {
                self.position += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn peek_char(&self) -> Option<char> {
        self.input[self.position..].chars().next()
    }

    fn bump_char(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.position += ch.len_utf8();
        Some(ch)
    }

    fn is_identifier_char(ch: char) -> bool {
        ch.is_alphanumeric() || ch == '_'
    }

    fn at_end(&mut self) -> bool {
        self.skip_whitespace();
        self.position >= self.input.len()
    }

    fn consume_symbol(&mut self, symbol: &str) -> bool {
        self.skip_whitespace();
        if self.input[self.position..].starts_with(symbol) {
            self.position += symbol.len();
            true
        } else {
            false
        }
    }

    fn consume_keyword(&mut self, keyword: &str) -> bool {
        self.skip_whitespace();
        let rest = &self.input[self.position..];
        if !rest.starts_with(keyword) {
            return false;
        }
        let after = rest[keyword.len()..].chars().next();
        if after.is_some_and(Self::is_identifier_char) {
            return false;
        }
        self.position += keyword.len();
        true
    }

    fn parse(mut self) -> Result<Expr, FormulaError> {
        let expression = self.parse_or()?;
        if !self.at_end() {
            return Err(FormulaError::Syntax(format!(
                "unexpected input at byte {}",
                self.position
            )));
        }
        Ok(expression)
    }

    fn parse_or(&mut self) -> Result<Expr, FormulaError> {
        let mut left = self.parse_and()?;
        loop {
            self.skip_whitespace();
            if self.consume_symbol("||") || self.consume_keyword("or") {
                let right = self.parse_and()?;
                left = Expr::Binary("or".to_string(), Box::new(left), Box::new(right));
            } else {
                return Ok(left);
            }
        }
    }

    fn parse_and(&mut self) -> Result<Expr, FormulaError> {
        let mut left = self.parse_comparison()?;
        loop {
            self.skip_whitespace();
            if self.consume_symbol("&&") || self.consume_keyword("and") {
                let right = self.parse_comparison()?;
                left = Expr::Binary("and".to_string(), Box::new(left), Box::new(right));
            } else {
                return Ok(left);
            }
        }
    }

    fn parse_comparison(&mut self) -> Result<Expr, FormulaError> {
        let mut left = self.parse_additive()?;
        loop {
            self.skip_whitespace();
            let operator = if self.consume_symbol("==") {
                Some("=")
            } else if self.consume_symbol("!=") {
                Some("!=")
            } else if self.consume_symbol("<=") {
                Some("<=")
            } else if self.consume_symbol(">=") {
                Some(">=")
            } else if self.consume_symbol("=") {
                Some("=")
            } else if self.consume_symbol("<") {
                Some("<")
            } else if self.consume_symbol(">") {
                Some(">")
            } else {
                None
            };
            let Some(operator) = operator else {
                return Ok(left);
            };
            let right = self.parse_additive()?;
            left = Expr::Binary(
                operator.to_string(),
                Box::new(left),
                Box::new(right),
            );
        }
    }

    fn parse_additive(&mut self) -> Result<Expr, FormulaError> {
        let mut left = self.parse_multiplicative()?;
        loop {
            self.skip_whitespace();
            let operator = if self.consume_symbol("+") {
                Some("+")
            } else if self.consume_symbol("-") {
                Some("-")
            } else {
                None
            };
            let Some(operator) = operator else {
                return Ok(left);
            };
            let right = self.parse_multiplicative()?;
            left = Expr::Binary(operator.to_string(), Box::new(left), Box::new(right));
        }
    }

    fn parse_multiplicative(&mut self) -> Result<Expr, FormulaError> {
        let mut left = self.parse_unary()?;
        loop {
            self.skip_whitespace();
            let operator = if self.consume_symbol("*") {
                Some("*")
            } else if self.consume_symbol("/") {
                Some("/")
            } else if self.consume_symbol("%") {
                Some("%")
            } else {
                None
            };
            let Some(operator) = operator else {
                return Ok(left);
            };
            let right = self.parse_unary()?;
            left = Expr::Binary(operator.to_string(), Box::new(left), Box::new(right));
        }
    }

    fn parse_unary(&mut self) -> Result<Expr, FormulaError> {
        self.skip_whitespace();
        if self.consume_symbol("-") {
            let operand = self.parse_unary()?;
            return Ok(Expr::Unary("-".to_string(), Box::new(operand)));
        }
        if self.consume_symbol("!") || self.consume_keyword("not") {
            let operand = self.parse_unary()?;
            return Ok(Expr::Unary("not".to_string(), Box::new(operand)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, FormulaError> {
        self.skip_whitespace();
        let Some(ch) = self.peek_char() else {
            return Err(FormulaError::Syntax("unexpected end of formula".to_string()));
        };
        if ch == '(' {
            self.bump_char();
            let expression = self.parse_or()?;
            if !self.consume_symbol(")") {
                return Err(FormulaError::Syntax("missing closing `)`".to_string()));
            }
            return Ok(expression);
        }
        if ch == '"' || ch == '\'' {
            return self.parse_string(ch);
        }
        if ch.is_ascii_digit() || (ch == '.' && self.input[self.position + 1..].starts_with(|c: char| c.is_ascii_digit())) {
            return self.parse_number();
        }
        if Self::is_identifier_char(ch) {
            return self.parse_identifier();
        }
        Err(FormulaError::Syntax(format!(
            "unexpected character `{ch}`"
        )))
    }

    fn parse_string(&mut self, quote: char) -> Result<Expr, FormulaError> {
        self.bump_char();
        let mut value = String::new();
        loop {
            let Some(ch) = self.bump_char() else {
                return Err(FormulaError::Syntax("unterminated string".to_string()));
            };
            if ch == quote {
                return Ok(Expr::Text(value));
            }
            if ch == '\\' {
                let Some(escaped) = self.bump_char() else {
                    return Err(FormulaError::Syntax("unterminated escape".to_string()));
                };
                value.push(match escaped {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    '"' => '"',
                    '\'' => '\'',
                    '\\' => '\\',
                    other => other,
                });
            } else {
                value.push(ch);
            }
        }
    }

    fn parse_number(&mut self) -> Result<Expr, FormulaError> {
        let start = self.position;
        let bytes = self.input.as_bytes();
        let mut seen_dot = false;
        let mut seen_exp = false;
        while self.position < bytes.len() {
            let ch = bytes[self.position] as char;
            if ch.is_ascii_digit() {
                self.position += 1;
            } else if ch == '.' && !seen_dot && !seen_exp {
                seen_dot = true;
                self.position += 1;
            } else if (ch == 'e' || ch == 'E') && !seen_exp {
                seen_exp = true;
                self.position += 1;
                if self.position < bytes.len()
                    && matches!(bytes[self.position], b'+' | b'-')
                {
                    self.position += 1;
                }
            } else {
                break;
            }
        }
        let text = &self.input[start..self.position];
        let number = Decimal::parse(text)
            .ok_or_else(|| FormulaError::Syntax(format!("invalid number `{text}`")))?;
        Ok(Expr::Number(number))
    }

    fn parse_identifier(&mut self) -> Result<Expr, FormulaError> {
        self.skip_whitespace();
        let start = self.position;
        while let Some(ch) = self.peek_char() {
            if Self::is_identifier_char(ch) {
                self.position += ch.len_utf8();
            } else {
                break;
            }
        }
        let name = self.input[start..self.position].to_string();
        if name == "true" {
            return Ok(Expr::Bool(true));
        }
        if name == "false" {
            return Ok(Expr::Bool(false));
        }
        self.skip_whitespace();
        if self.peek_char() == Some('(') {
            self.bump_char();
            let mut args = Vec::new();
            self.skip_whitespace();
            if self.peek_char() == Some(')') {
                self.bump_char();
                return Ok(Expr::Call(name, args));
            }
            loop {
                args.push(self.parse_or()?);
                self.skip_whitespace();
                if self.peek_char() == Some(',') {
                    self.bump_char();
                } else if self.peek_char() == Some(')') {
                    self.bump_char();
                    break;
                } else {
                    return Err(FormulaError::Syntax(format!(
                        "expected `,` or `)` in call to `{name}`"
                    )));
                }
            }
            return Ok(Expr::Call(name, args));
        }
        Ok(Expr::Property(name))
    }
}

struct Context<'a> {
    data_source: &'a DataSource,
    row: &'a Page,
    stack: Vec<String>,
}

impl Context<'_> {
    fn property_value(&mut self, name: &str) -> Result<Value, FormulaError> {
        let Some(property) = resolve_property(self.data_source, name) else {
            return Err(FormulaError::UnknownProperty(name.to_string()));
        };
        let property = property.clone();
        if property.r#type == PropertyType::Formula {
            let expression = match &property.config {
                PropertyConfig::Formula { expression } => expression.clone(),
                _ => String::new(),
            };
            if self.stack.iter().any(|item| item == &property.id) {
                return Err(FormulaError::Cycle(property.name));
            }
            self.stack.push(property.id.clone());
            let result = self.evaluate_expression(&expression);
            self.stack.pop();
            return result.map(|value| match value {
                Value::Empty => Value::Empty,
                other => other,
            });
        }
        let value = self
            .row
            .properties
            .get(&property.id)
            .map(|property| value_from_property(&property.value))
            .unwrap_or(Value::Empty);
        Ok(value)
    }

    fn evaluate_property(&mut self, property_id: &str) -> Result<FormulaResult, FormulaError> {
        let property = self
            .data_source
            .properties
            .values()
            .find(|property| property.id == property_id)
            .ok_or_else(|| FormulaError::UnknownProperty(property_id.to_string()))?;
        let expression = match &property.config {
            PropertyConfig::Formula { expression } => expression.clone(),
            _ => return Ok(FormulaResult::Unsupported),
        };
        if self.stack.iter().any(|item| item == &property.id) {
            return Err(FormulaError::Cycle(property.name.clone()));
        }
        self.stack.push(property.id.clone());
        let value = self.evaluate_expression(&expression);
        self.stack.pop();
        Ok(value?.into_result())
    }

    fn evaluate_expression(&mut self, expression: &str) -> Result<Value, FormulaError> {
        if expression.trim().is_empty() {
            return Err(FormulaError::Syntax("empty formula".to_string()));
        }
        let ast = Parser::new(expression).parse()?;
        self.eval(&ast)
    }

    fn eval(&mut self, expression: &Expr) -> Result<Value, FormulaError> {
        match expression {
            Expr::Number(number) => Ok(Value::Number(*number)),
            Expr::Text(text) => Ok(Value::Text(text.clone())),
            Expr::Bool(value) => Ok(Value::Bool(*value)),
            Expr::Property(name) => self.property_value(name),
            Expr::Unary(operator, operand) => {
                let value = self.eval(operand)?;
                match operator.as_str() {
                    "-" => Ok(Value::Number(value.as_number()?.checked_neg().ok_or_else(
                        || FormulaError::Message("number out of range".to_string()),
                    )?)),
                    "not" => Ok(Value::Bool(!value.truthy())),
                    other => Err(FormulaError::Syntax(format!(
                        "unknown unary operator `{other}`"
                    ))),
                }
            }
            Expr::Binary(operator, left, right) => self.eval_binary(operator, left, right),
            Expr::Call(name, args) => self.eval_call(name, args),
        }
    }

    fn eval_binary(
        &mut self,
        operator: &str,
        left: &Expr,
        right: &Expr,
    ) -> Result<Value, FormulaError> {
        if operator == "and" {
            let left = self.eval(left)?;
            if !left.truthy() {
                return Ok(Value::Bool(false));
            }
            return Ok(Value::Bool(self.eval(right)?.truthy()));
        }
        if operator == "or" {
            let left = self.eval(left)?;
            if left.truthy() {
                return Ok(Value::Bool(true));
            }
            return Ok(Value::Bool(self.eval(right)?.truthy()));
        }
        let left = self.eval(left)?;
        let right = self.eval(right)?;
        match operator {
            "+" => match (&left, &right) {
                (Value::Text(_), _) | (_, Value::Text(_)) => {
                    Ok(Value::Text(format!("{}{}", left.as_text(), right.as_text())))
                }
                _ => Ok(Value::Number(
                    left.as_number()?
                        .checked_add(right.as_number()?)
                        .ok_or_else(|| FormulaError::Message("number out of range".to_string()))?,
                )),
            },
            "-" => Ok(Value::Number(
                left.as_number()?
                    .checked_sub(right.as_number()?)
                    .ok_or_else(|| FormulaError::Message("number out of range".to_string()))?,
            )),
            "*" => Ok(Value::Number(
                left.as_number()?
                    .checked_mul(right.as_number()?)
                    .ok_or_else(|| FormulaError::Message("number out of range".to_string()))?,
            )),
            "/" => {
                let divisor = right.as_number()?;
                if divisor.is_zero() {
                    return Err(FormulaError::DivisionByZero);
                }
                Ok(Value::Number(
                    left.as_number()?
                        .checked_div(divisor)
                        .ok_or_else(|| FormulaError::Message("number out of range".to_string()))?,
                ))
            }
            "%" => {
                let divisor = right.as_number()?;
                if divisor.is_zero() {
                    return Err(FormulaError::DivisionByZero);
                }
                Ok(Value::Number(
                    left.as_number()?
                        .checked_rem(divisor)
                        .ok_or_else(|| FormulaError::Message("number out of range".to_string()))?,
                ))
            }
            "=" | "!=" => {
                let equal = match (&left, &right) {
                    (Value::Number(a), Value::Number(b)) => a == b,
                    (Value::Bool(a), Value::Bool(b)) => a == b,
                    (Value::Date(a), Value::Date(b)) => a == b,
                    (Value::Empty, Value::Empty) => true,
                    _ => left.as_text() == right.as_text(),
                };
                Ok(Value::Bool(if operator == "=" { equal } else { !equal }))
            }
            "<" | "<=" | ">" | ">=" => {
                let ordering = match (&left, &right) {
                    (Value::Number(a), Value::Number(b)) => a.cmp(b),
                    _ => left.as_text().cmp(&right.as_text()),
                };
                Ok(Value::Bool(match operator {
                    "<" => ordering.is_lt(),
                    "<=" => ordering.is_le(),
                    ">" => ordering.is_gt(),
                    ">=" => ordering.is_ge(),
                    _ => false,
                }))
            }
            other => Err(FormulaError::Syntax(format!(
                "unknown binary operator `{other}`"
            ))),
        }
    }

    fn eval_call(&mut self, name: &str, args: &[Expr]) -> Result<Value, FormulaError> {
        let lower = name.to_ascii_lowercase();
        if lower == "if" {
            if args.len() != 3 {
                return Err(FormulaError::Arity("if expects 3 arguments".to_string()));
            }
            let condition = self.eval(&args[0])?;
            return if condition.truthy() {
                self.eval(&args[1])
            } else {
                self.eval(&args[2])
            };
        }
        if lower == "prop" {
            if args.len() != 1 {
                return Err(FormulaError::Arity("prop expects 1 argument".to_string()));
            }
            let key = self.eval(&args[0])?.as_text();
            return self.property_value(&key);
        }
        if lower == "sum" {
            let mut total = Decimal::ZERO;
            for arg in args {
                total = total
                    .checked_add(self.eval(arg)?.as_number()?)
                    .ok_or_else(|| FormulaError::Message("number out of range".to_string()))?;
            }
            return Ok(Value::Number(total));
        }
        if lower == "min" || lower == "max" {
            if args.is_empty() {
                return Err(FormulaError::Arity(format!(
                    "{lower} expects at least one argument"
                )));
            }
            let mut result = self.eval(&args[0])?.as_number()?;
            for arg in &args[1..] {
                let number = self.eval(arg)?.as_number()?;
                result = if lower == "min" {
                    result.min(number)
                } else {
                    result.max(number)
                };
            }
            return Ok(Value::Number(result));
        }
        let values: Vec<Value> = args
            .iter()
            .map(|arg| self.eval(arg))
            .collect::<Result<_, _>>()?;
        match lower.as_str() {
            "abs" => Ok(Value::Number(
                values
                    .first()
                    .ok_or_else(|| FormulaError::Arity("abs expects 1 argument".to_string()))?
                    .as_number()?
                    .checked_abs()
                    .ok_or_else(|| FormulaError::Message("number out of range".to_string()))?,
            )),
            "round" => single_number(&values, "round").map(|number| Value::Number(number.round())),
            "floor" => single_number(&values, "floor").map(|number| {
                let truncated = number.to_i64_trunc().unwrap_or(0);
                let truncated_decimal = Decimal::from(truncated);
                if number.to_string().starts_with('-') && number != truncated_decimal {
                    Value::Number(Decimal::from(truncated - 1))
                } else {
                    Value::Number(truncated_decimal)
                }
            }),
            "ceil" => single_number(&values, "ceil").map(|number| {
                let truncated = number.to_i64_trunc().unwrap_or(0);
                let truncated_decimal = Decimal::from(truncated);
                if number != truncated_decimal {
                    Value::Number(Decimal::from(truncated + 1))
                } else {
                    Value::Number(truncated_decimal)
                }
            }),
            "concat" => Ok(Value::Text(
                values
                    .iter()
                    .map(Value::as_text)
                    .collect::<Vec<_>>()
                    .join(""),
            )),
            "length" => Ok(Value::Number(Decimal::from(
                values
                    .first()
                    .map(Value::as_text)
                    .unwrap_or_default()
                    .chars()
                    .count() as i64,
            ))),
            "lower" => Ok(Value::Text(
                values
                    .first()
                    .map(Value::as_text)
                    .unwrap_or_default()
                    .to_lowercase(),
            )),
            "upper" => Ok(Value::Text(
                values
                    .first()
                    .map(Value::as_text)
                    .unwrap_or_default()
                    .to_uppercase(),
            )),
            "contains" => {
                if values.len() != 2 {
                    return Err(FormulaError::Arity(
                        "contains expects 2 arguments".to_string(),
                    ));
                }
                Ok(Value::Bool(
                    values[0].as_text().contains(&values[1].as_text()),
                ))
            }
            "empty" => Ok(Value::Bool(
                values
                    .first()
                    .map(|value| matches!(value, Value::Empty) || value.as_text().is_empty())
                    .unwrap_or(true),
            )),
            "and" => Ok(Value::Bool(values.iter().all(Value::truthy))),
            "or" => Ok(Value::Bool(values.iter().any(Value::truthy))),
            "not" => Ok(Value::Bool(
                !values.first().map(Value::truthy).unwrap_or(false),
            )),
            "tostring" | "text" => Ok(Value::Text(
                values.first().map(Value::as_text).unwrap_or_default(),
            )),
            "tonumber" | "value" => match values.first() {
                Some(Value::Number(number)) => Ok(Value::Number(*number)),
                Some(value) => Decimal::parse(&value.as_text())
                    .map(Value::Number)
                    .ok_or_else(|| FormulaError::Type("cannot convert to number".to_string())),
                None => Ok(Value::Number(Decimal::ZERO)),
            },
            other => Err(FormulaError::UnknownFunction(other.to_string())),
        }
    }
}

fn single_number(values: &[Value], name: &str) -> Result<Decimal, FormulaError> {
    if values.len() != 1 {
        return Err(FormulaError::Arity(format!(
            "{name} expects 1 argument"
        )));
    }
    values[0].as_number()
}

/// Evaluate an expression against one data-source row.
pub fn evaluate(
    expression: &str,
    data_source: &DataSource,
    row: &Page,
) -> Result<FormulaResult, FormulaError> {
    let mut context = Context {
        data_source,
        row,
        stack: Vec::new(),
    };
    Ok(context.evaluate_expression(expression)?.into_result())
}

/// Evaluate one formula property, including nested formula references and
/// cycle detection.
pub fn evaluate_property(
    data_source: &DataSource,
    row: &Page,
    property_id: &str,
) -> Result<FormulaResult, FormulaError> {
    let mut context = Context {
        data_source,
        row,
        stack: Vec::new(),
    };
    context.evaluate_property(property_id)
}
