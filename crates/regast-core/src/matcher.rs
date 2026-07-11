use std::fmt;

use regast_syntax::Pattern;

use crate::{
    Disambiguation, IrKind, IrPool, Lowering, Value, deriv::deriv, inj::inj, lower::lower,
    mkeps::mkeps, simp::simp,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoMatch {
    pub char_index: usize,
    pub at_end: bool,
}

impl fmt::Display for NoMatch {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.at_end {
            write!(formatter, "input ended before the pattern could match")
        } else {
            write!(
                formatter,
                "pattern cannot match at character {}",
                self.char_index
            )
        }
    }
}

impl std::error::Error for NoMatch {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceStep {
    pub char_index: usize,
    pub c: char,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug)]
pub struct Matcher {
    pattern: Pattern,
    pool: IrPool,
    lowering: Lowering,
    disambiguation: Disambiguation,
    size_limit: usize,
}

impl Matcher {
    #[must_use]
    pub fn new(pattern: Pattern, disambiguation: Disambiguation, size_limit: usize) -> Self {
        let mut pool = IrPool::new();
        let lowering = lower(&pattern, &mut pool);
        Self {
            pattern,
            pool,
            lowering,
            disambiguation,
            size_limit,
        }
    }

    #[must_use]
    pub fn pattern(&self) -> &Pattern {
        &self.pattern
    }

    #[must_use]
    pub const fn disambiguation(&self) -> Disambiguation {
        self.disambiguation
    }

    #[must_use]
    pub fn lowering(&self) -> &Lowering {
        &self.lowering
    }

    #[must_use]
    pub fn pool(&self) -> &IrPool {
        &self.pool
    }

    /// Parse an entire input and reconstruct its typed IR value.
    ///
    /// # Errors
    ///
    /// Returns [`NoMatch`] at the first dead derivative or when the final derivative is not
    /// nullable.
    pub fn parse_value(&mut self, input: &str) -> Result<Value, NoMatch> {
        let mut trace = Vec::with_capacity(input.chars().count());
        let mut root = self.lowering.root;
        for (index, c) in input.chars().enumerate() {
            let derivative = deriv(&mut self.pool, root, c);
            let (simple, rect) = simp(&mut self.pool, derivative);
            trace.push((root, c, rect));
            root = simple;
            if root == self.pool.zero() {
                return Err(NoMatch {
                    char_index: index,
                    at_end: false,
                });
            }
            if self.pool.len() > self.size_limit {
                return Err(NoMatch {
                    char_index: index,
                    at_end: false,
                });
            }
        }
        if !self.pool.nullable(root) {
            return Err(NoMatch {
                char_index: input.chars().count(),
                at_end: true,
            });
        }
        let mut value = mkeps(&mut self.pool, root);
        for (previous, c, rect) in trace.into_iter().rev() {
            value = self.pool.rect(rect).apply(&self.pool, value);
            value = inj(&mut self.pool, previous, c, value);
        }
        debug_assert!(value.typed_by(&self.pool, self.lowering.root));
        debug_assert_eq!(value.flatten(), input);
        Ok(value)
    }

    pub fn is_match(&mut self, input: &str) -> bool {
        let mut root = self.lowering.root;
        for c in input.chars() {
            let derivative = deriv(&mut self.pool, root, c);
            root = simp(&mut self.pool, derivative).0;
            if matches!(self.pool.kind(root), IrKind::Zero) {
                return false;
            }
        }
        self.pool.nullable(root)
    }

    pub fn trace(&mut self, input: &str) -> Vec<TraceStep> {
        let mut result = Vec::new();
        let mut root = self.lowering.root;
        for (index, c) in input.chars().enumerate() {
            let before = self.pool.display(root);
            let derivative = deriv(&mut self.pool, root, c);
            root = simp(&mut self.pool, derivative).0;
            result.push(TraceStep {
                char_index: index,
                c,
                before,
                after: self.pool.display(root),
            });
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matcher(pattern: &str) -> Matcher {
        Matcher::new(
            Pattern::parse(pattern).unwrap(),
            Disambiguation::Posix,
            100_000,
        )
    }

    #[test]
    fn parses_and_reconstructs_input() {
        for (pattern, input) in [
            ("", ""),
            ("a", "a"),
            ("a|b", "b"),
            ("ab", "ab"),
            ("(a|b)*c", "abac"),
            ("a{2,4}", "aaa"),
            ("(a?)*", "aa"),
        ] {
            let value = matcher(pattern).parse_value(input).unwrap();
            assert_eq!(value.flatten(), input, "pattern {pattern}");
        }
    }

    #[test]
    fn rejects_non_matches() {
        assert!(!matcher("a+b").is_match("abx"));
        assert!(matcher("a+b").is_match("aaab"));
    }
}
