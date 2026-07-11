use std::{fmt, sync::Arc};

use regast_syntax::Pattern;

use crate::{
    Disambiguation, IrKind, IrPool, Lowering, Value, deriv::deriv, inj::inj, lower::lower,
    mkeps::mkeps, simp::simp, tree::ParseTree,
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
pub enum MatchError {
    NoMatch(NoMatch),
    SizeLimitExceeded { limit: usize, states: usize },
}

impl fmt::Display for MatchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoMatch(error) => error.fmt(formatter),
            Self::SizeLimitExceeded { limit, states } => write!(
                formatter,
                "derivative state limit exceeded: {states} states (limit {limit})"
            ),
        }
    }
}

impl std::error::Error for MatchError {}

impl From<NoMatch> for MatchError {
    fn from(error: NoMatch) -> Self {
        Self::NoMatch(error)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceStep {
    pub char_index: usize,
    pub c: char,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug)]
pub struct Matcher {
    pattern: Arc<Pattern>,
    pool: IrPool,
    lowering: Lowering,
    disambiguation: Disambiguation,
    size_limit: usize,
}

impl Matcher {
    #[must_use]
    pub fn new(pattern: Pattern, disambiguation: Disambiguation, size_limit: usize) -> Self {
        let mut pool = IrPool::new();
        let lowering = lower(&pattern, &mut pool, disambiguation);
        Self {
            pattern: Arc::new(pattern),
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
    /// Returns [`MatchError::NoMatch`] at the first dead derivative or when the final derivative
    /// is not nullable, and [`MatchError::SizeLimitExceeded`] on resource exhaustion.
    pub fn parse_value(&mut self, input: &str) -> Result<Value, MatchError> {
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
                }
                .into());
            }
            if self.pool.len() > self.size_limit {
                return Err(MatchError::SizeLimitExceeded {
                    limit: self.size_limit,
                    states: self.pool.len(),
                });
            }
        }
        if !self.pool.nullable(root) {
            return Err(NoMatch {
                char_index: input.chars().count(),
                at_end: true,
            }
            .into());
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

    /// Parse an entire input and expose the derivation in AST vocabulary.
    ///
    /// # Errors
    ///
    /// Returns [`MatchError::NoMatch`] if the entire input is not in the pattern's language, and
    /// [`MatchError::SizeLimitExceeded`] on resource exhaustion.
    pub fn parse(&mut self, input: &str) -> Result<ParseTree, MatchError> {
        let value = self.parse_value(input)?;
        Ok(ParseTree::build(
            Arc::clone(&self.pattern),
            &self.lowering,
            &self.pool,
            value,
            input,
            self.disambiguation,
        ))
    }

    /// Check an entire input without discarding resource-limit failures.
    ///
    /// # Errors
    ///
    /// Returns [`MatchError::SizeLimitExceeded`] if the derivative-state limit is exceeded.
    pub fn try_is_match(&mut self, input: &str) -> Result<bool, MatchError> {
        let mut root = self.lowering.root;
        for c in input.chars() {
            let derivative = deriv(&mut self.pool, root, c);
            root = simp(&mut self.pool, derivative).0;
            if matches!(self.pool.kind(root), IrKind::Zero) {
                return Ok(false);
            }
            if self.pool.len() > self.size_limit {
                return Err(MatchError::SizeLimitExceeded {
                    limit: self.size_limit,
                    states: self.pool.len(),
                });
            }
        }
        Ok(self.pool.nullable(root))
    }

    pub fn is_match(&mut self, input: &str) -> bool {
        self.try_is_match(input).unwrap_or(false)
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

    #[test]
    fn rectifies_simplified_star_elements() {
        for (pattern, input) in [("(()a)*", "aa"), ("((?:)a)*", "aaa")] {
            let value = matcher(pattern).parse_value(input).unwrap();
            assert_eq!(value.flatten(), input);
        }
    }

    #[test]
    fn reports_size_limit_separately_from_non_match() {
        let mut matcher =
            Matcher::new(Pattern::parse("(a|b)*c").unwrap(), Disambiguation::Posix, 2);
        assert!(matches!(
            matcher.parse_value("abc"),
            Err(MatchError::SizeLimitExceeded { limit: 2, .. })
        ));
    }

    #[test]
    fn rectification_matches_unsimplified_derivation() {
        for (pattern, input) in [
            ("ab", "ab"),
            ("a|b", "b"),
            ("(a|b)*c", "abac"),
            ("a{1,3}b", "aaab"),
        ] {
            let simplified = matcher(pattern).parse_value(input).unwrap();
            let mut raw = matcher(pattern);
            let mut root = raw.lowering.root;
            let mut trace = Vec::new();
            for c in input.chars() {
                trace.push((root, c));
                root = deriv(&mut raw.pool, root, c);
            }
            assert!(raw.pool.nullable(root));
            let mut value = mkeps(&mut raw.pool, root);
            for (previous, c) in trace.into_iter().rev() {
                value = inj(&mut raw.pool, previous, c, value);
            }
            assert_eq!(simplified, value, "pattern {pattern}");
        }
    }
}
