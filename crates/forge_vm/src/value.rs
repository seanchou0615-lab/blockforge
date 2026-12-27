//! Runtime values. Loosely typed like Scratch: numbers, text and booleans
//! convert into each other where it makes sense instead of erroring.

use forge_lang::bytecode::Const;
use forge_lang::print::fmt_num;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;

pub type List = Rc<RefCell<Vec<Value>>>;

#[derive(Clone, Debug, Default)]
pub enum Value {
    #[default]
    Nil,
    Num(f64),
    Bool(bool),
    Str(Rc<str>),
    List(List),
}

impl Value {
    pub fn str(s: &str) -> Value {
        Value::Str(Rc::from(s))
    }

    pub fn list(items: Vec<Value>) -> Value {
        Value::List(Rc::new(RefCell::new(items)))
    }

    pub fn from_const(c: &Const) -> Value {
        match c {
            Const::Nil => Value::Nil,
            Const::Num(n) => Value::Num(*n),
            Const::Bool(b) => Value::Bool(*b),
            Const::Str(s) => Value::str(s),
            Const::List(items) => Value::list(items.iter().map(Value::from_const).collect()),
        }
    }

    #[inline]
    pub fn num(&self) -> f64 {
        match self {
            Value::Num(n) => *n,
            Value::Bool(b) => *b as u8 as f64,
            Value::Str(s) => s.trim().parse().unwrap_or(0.0),
            Value::Nil | Value::List(_) => 0.0,
        }
    }

    #[inline]
    pub fn truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0 && !n.is_nan(),
            Value::Str(s) => !s.is_empty() && &**s != "false",
            Value::Nil => false,
            Value::List(_) => true,
        }
    }

    /// Numeric view if this value "looks like" a number.
    fn as_numeric(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            Value::Bool(b) => Some(*b as u8 as f64),
            Value::Str(s) => {
                let t = s.trim();
                if t.is_empty() {
                    None
                } else {
                    t.parse().ok()
                }
            }
            _ => None,
        }
    }

    pub fn loose_eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Num(a), Value::Num(b)) => a == b,
            (Value::Nil, Value::Nil) => true,
            (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b) || *a.borrow() == *b.borrow(),
            (Value::Bool(a), Value::Bool(b)) => a == b,
            _ => match (self.as_numeric(), other.as_numeric()) {
                (Some(a), Some(b)) => a == b,
                _ => self.to_string().eq_ignore_ascii_case(&other.to_string()),
            },
        }
    }

    pub fn compare(&self, other: &Value) -> Ordering {
        if let (Value::Num(a), Value::Num(b)) = (self, other) {
            return a.partial_cmp(b).unwrap_or(Ordering::Equal);
        }
        match (self.as_numeric(), other.as_numeric()) {
            (Some(a), Some(b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
            _ => self.to_string().to_lowercase().cmp(&other.to_string().to_lowercase()),
        }
    }

    /// Deep copy (lists are copied recursively), used when cloning sprites.
    pub fn deep_copy(&self) -> Value {
        match self {
            Value::List(l) => Value::list(l.borrow().iter().map(Value::deep_copy).collect()),
            v => v.clone(),
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        self.loose_eq(other)
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Nil => Ok(()),
            Value::Num(n) => {
                if n.is_finite() {
                    f.write_str(&fmt_num(*n))
                } else if n.is_nan() {
                    f.write_str("NaN")
                } else if *n > 0.0 {
                    f.write_str("Infinity")
                } else {
                    f.write_str("-Infinity")
                }
            }
            Value::Bool(b) => write!(f, "{b}"),
            Value::Str(s) => f.write_str(s),
            Value::List(l) => {
                f.write_str("[")?;
                for (i, v) in l.borrow().iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{v}")?;
                }
                f.write_str("]")
            }
        }
    }
}

impl From<f64> for Value {
    fn from(n: f64) -> Self {
        Value::Num(n)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::str(s)
    }
}
