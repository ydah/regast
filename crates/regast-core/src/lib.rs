//! Derivative-based regular-expression parsing.

mod antimirov;
mod backend;
mod deriv;
mod disambig;
mod inj;
mod ir;
mod lower;
mod matcher;
mod mkeps;
mod pool;
mod simp;
mod tagged_nfa;
mod tree;
mod value;
mod value_composite;
mod value_order;
mod value_parser;
mod value_set;

pub use backend::Backend;
pub use disambig::Disambiguation;
pub use ir::{IrId, IrKind, Prov};
pub use lower::Lowering;
pub use matcher::{MatchError, Matcher, NoMatch, TraceStep};
pub use pool::IrPool;
pub use tree::{ParseTree, ParseTreeWalk, PtKind, PtNode};
pub use value::Value;
