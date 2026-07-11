use crate::{Cursor, Pattern};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    SkipChildren,
}

pub trait Visitor {
    type Output;
    type Err;

    /// Called before visiting a node's children.
    ///
    /// # Errors
    ///
    /// Implementations may return their visitor-specific error.
    fn enter(&mut self, _node: Cursor<'_>) -> Result<Flow, Self::Err> {
        Ok(Flow::Continue)
    }

    /// Called after visiting a node's children.
    ///
    /// # Errors
    ///
    /// Implementations may return their visitor-specific error.
    fn leave(&mut self, _node: Cursor<'_>) -> Result<(), Self::Err> {
        Ok(())
    }

    /// Consume the visitor and return its output.
    ///
    /// # Errors
    ///
    /// Implementations may return their visitor-specific error.
    fn finish(self) -> Result<Self::Output, Self::Err>;
}

/// Walk `pattern` without recursion and drive `visitor`.
///
/// # Errors
///
/// Returns the first error reported by `visitor`.
pub fn visit<V: Visitor>(pattern: &Pattern, mut visitor: V) -> Result<V::Output, V::Err> {
    let mut stack = vec![(pattern.root(), false)];
    while let Some((node, leaving)) = stack.pop() {
        if leaving {
            visitor.leave(node)?;
            continue;
        }
        let flow = visitor.enter(node)?;
        stack.push((node, true));
        if flow == Flow::Continue {
            stack.extend(node.children().rev().map(|child| (child, false)));
        }
    }
    visitor.finish()
}
