use std::collections::HashSet;

use toml::{Table, Value};

use crate::{Error, Result};

/// Typed, validated access to the parameters of a step.
///
/// Every read marks the key as used; [`Params::finish`] rejects unknown keys
/// so typos in TOML files or on the command line are reported.
pub struct Params<'a> {
    step: &'a str,
    table: &'a Table,
    used: HashSet<String>,
}

impl<'a> Params<'a> {
    pub fn new(step: &'a str, table: &'a Table) -> Self {
        Self {
            step,
            table,
            used: HashSet::new(),
        }
    }

    pub fn error(&self, message: impl Into<String>) -> Error {
        Error::StepParam {
            step: self.step.to_string(),
            message: message.into(),
        }
    }

    fn take(&mut self, key: &str) -> Option<&'a Value> {
        let value = self.table.get(key);
        if value.is_some() {
            self.used.insert(key.to_string());
        }
        value
    }

    pub fn opt_f32(&mut self, key: &str) -> Result<Option<f32>> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::Float(f)) => Ok(Some(*f as f32)),
            Some(Value::Integer(i)) => Ok(Some(*i as f32)),
            Some(v) => Err(self.error(format!("'{key}' must be a number, got {v}"))),
        }
    }

    pub fn f32(&mut self, key: &str, default: f32) -> Result<f32> {
        Ok(self.opt_f32(key)?.unwrap_or(default))
    }

    pub fn f32_in(&mut self, key: &str, default: f32, min: f32, max: f32) -> Result<f32> {
        let v = self.f32(key, default)?;
        if !(min..=max).contains(&v) {
            return Err(self.error(format!("'{key}' must be between {min} and {max}, got {v}")));
        }
        Ok(v)
    }

    pub fn opt_u32(&mut self, key: &str) -> Result<Option<u32>> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::Integer(i)) if (0..=u32::MAX as i64).contains(i) => Ok(Some(*i as u32)),
            Some(v) => Err(self.error(format!("'{key}' must be a non-negative integer, got {v}"))),
        }
    }

    pub fn u32(&mut self, key: &str, default: u32) -> Result<u32> {
        Ok(self.opt_u32(key)?.unwrap_or(default))
    }

    pub fn bool(&mut self, key: &str, default: bool) -> Result<bool> {
        match self.take(key) {
            None => Ok(default),
            Some(Value::Boolean(b)) => Ok(*b),
            Some(v) => Err(self.error(format!("'{key}' must be true or false, got {v}"))),
        }
    }

    pub fn choice<T: Copy>(&mut self, key: &str, default: T, options: &[(&str, T)]) -> Result<T> {
        let names = || {
            options
                .iter()
                .map(|(n, _)| *n)
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self.take(key) {
            None => Ok(default),
            Some(Value::String(s)) => options
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(s))
                .map(|(_, v)| *v)
                .ok_or_else(|| {
                    self.error(format!("'{key}' must be one of: {}, got '{s}'", names()))
                }),
            Some(v) => Err(self.error(format!("'{key}' must be one of: {}, got {v}", names()))),
        }
    }

    /// Fails if parameters were provided that the step does not know.
    pub fn finish(self) -> Result<()> {
        let unknown: Vec<&str> = self
            .table
            .keys()
            .filter(|k| !self.used.contains(k.as_str()))
            .map(String::as_str)
            .collect();
        if unknown.is_empty() {
            Ok(())
        } else {
            Err(self.error(format!(
                "unknown parameter(s): {} (see `komaink steps show {}`)",
                unknown.join(", "),
                self.step
            )))
        }
    }
}
