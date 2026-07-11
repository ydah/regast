use regast_syntax::AnchorKind;

use crate::{IrId, IrKind, IrPool, Prov, ir::ClassSetId};

type StateId = u32;

#[derive(Clone, Debug, Default)]
struct State {
    transitions: Vec<Transition>,
}

#[derive(Clone, Debug)]
enum Transition {
    Epsilon {
        target: StateId,
        tag: Option<Prov>,
    },
    Assertion {
        kind: AnchorKind,
        target: StateId,
        tag: Prov,
    },
    Class {
        set: ClassSetId,
        target: StateId,
        tag: Prov,
    },
}

#[derive(Clone, Copy, Debug)]
struct Fragment {
    start: StateId,
    end: StateId,
}

enum CompileTask {
    Visit(IrId),
    Build(IrKind),
}

/// Thompson NFA whose transitions retain their source-IR provenance.
#[derive(Clone, Debug)]
pub(crate) struct TaggedNfa {
    states: Vec<State>,
    start: StateId,
    accept: StateId,
}

impl TaggedNfa {
    pub(crate) fn compile(pool: &IrPool, root: IrId) -> Self {
        let mut compiler = Compiler::default();
        let mut tasks = vec![CompileTask::Visit(root)];
        let mut fragments = Vec::new();

        while let Some(task) = tasks.pop() {
            match task {
                CompileTask::Visit(id) => {
                    let kind = pool.kind(id).clone();
                    match kind {
                        IrKind::Alt(left, right, ..) | IrKind::Seq(left, right, ..) => {
                            tasks.push(CompileTask::Build(kind));
                            tasks.push(CompileTask::Visit(right));
                            tasks.push(CompileTask::Visit(left));
                        }
                        IrKind::Star(inner, ..) => {
                            tasks.push(CompileTask::Build(kind));
                            tasks.push(CompileTask::Visit(inner));
                        }
                        IrKind::Zero | IrKind::One | IrKind::Anchor(..) | IrKind::Class(..) => {
                            fragments.push(compiler.build_leaf(&kind));
                        }
                    }
                }
                CompileTask::Build(kind) => {
                    let fragment = compiler.build_composite(&kind, &mut fragments);
                    fragments.push(fragment);
                }
            }
        }

        let root = fragments.pop().expect("root fragment compiled");
        debug_assert!(fragments.is_empty());
        Self {
            states: compiler.states,
            start: root.start,
            accept: root.end,
        }
    }

    pub(crate) fn state_count(&self) -> usize {
        debug_assert!(self.tagged_transition_count() <= self.transition_count());
        self.states.len()
    }

    pub(crate) fn is_match(
        &self,
        pool: &IrPool,
        input: &str,
        base: usize,
        full_len: usize,
    ) -> bool {
        let mut current = self.closure([self.start], base, full_len);
        for (offset, c) in input.char_indices() {
            let mut next = Vec::new();
            for &state in &current {
                for transition in &self.states[state as usize].transitions {
                    let Transition::Class { set, target, .. } = transition else {
                        continue;
                    };
                    if pool.get_class_set(*set).contains(c) {
                        next.push(*target);
                    }
                }
            }
            if next.is_empty() {
                return false;
            }
            current = self.closure(next, base + offset + c.len_utf8(), full_len);
        }
        current.contains(&self.accept)
    }

    fn closure(
        &self,
        initial: impl IntoIterator<Item = StateId>,
        position: usize,
        full_len: usize,
    ) -> Vec<StateId> {
        let mut seen = vec![false; self.states.len()];
        let mut stack: Vec<_> = initial.into_iter().collect();
        let mut result = Vec::new();
        while let Some(state) = stack.pop() {
            if seen[state as usize] {
                continue;
            }
            seen[state as usize] = true;
            result.push(state);
            for transition in &self.states[state as usize].transitions {
                match transition {
                    Transition::Epsilon { target, .. } => stack.push(*target),
                    Transition::Assertion { kind, target, .. }
                        if assertion_holds(*kind, position, full_len) =>
                    {
                        stack.push(*target);
                    }
                    Transition::Assertion { .. } | Transition::Class { .. } => {}
                }
            }
        }
        result
    }

    fn transition_count(&self) -> usize {
        self.states
            .iter()
            .map(|state| state.transitions.len())
            .sum()
    }

    fn tagged_transition_count(&self) -> usize {
        self.states
            .iter()
            .flat_map(|state| &state.transitions)
            .filter(|transition| transition.provenance().is_some())
            .count()
    }
}

impl Transition {
    const fn provenance(&self) -> Option<Prov> {
        match self {
            Self::Epsilon { tag, .. } => *tag,
            Self::Assertion { tag, .. } | Self::Class { tag, .. } => Some(*tag),
        }
    }
}

#[derive(Default)]
struct Compiler {
    states: Vec<State>,
}

impl Compiler {
    fn state(&mut self) -> StateId {
        let id = u32::try_from(self.states.len()).expect("NFA state arena exceeds u32");
        self.states.push(State::default());
        id
    }

    fn edge(&mut self, source: StateId, transition: Transition) {
        self.states[source as usize].transitions.push(transition);
    }

    fn endpoints(&mut self) -> Fragment {
        Fragment {
            start: self.state(),
            end: self.state(),
        }
    }

    fn build_leaf(&mut self, kind: &IrKind) -> Fragment {
        let fragment = self.endpoints();
        let transition = match kind {
            IrKind::Zero => return fragment,
            IrKind::One => Transition::Epsilon {
                target: fragment.end,
                tag: None,
            },
            IrKind::Anchor(kind, tag) => Transition::Assertion {
                kind: *kind,
                target: fragment.end,
                tag: *tag,
            },
            IrKind::Class(set, tag) => Transition::Class {
                set: *set,
                target: fragment.end,
                tag: *tag,
            },
            IrKind::Alt(..) | IrKind::Seq(..) | IrKind::Star(..) => unreachable!("composite IR"),
        };
        self.edge(fragment.start, transition);
        fragment
    }

    fn build_composite(&mut self, kind: &IrKind, fragments: &mut Vec<Fragment>) -> Fragment {
        match kind {
            IrKind::Alt(_, _, tag, _) => {
                let right = fragments.pop().expect("right fragment");
                let left = fragments.pop().expect("left fragment");
                let result = self.endpoints();
                self.epsilon(result.start, left.start, *tag);
                self.epsilon(result.start, right.start, *tag);
                self.epsilon(left.end, result.end, *tag);
                self.epsilon(right.end, result.end, *tag);
                result
            }
            IrKind::Seq(_, _, tag) => {
                let right = fragments.pop().expect("right fragment");
                let left = fragments.pop().expect("left fragment");
                self.epsilon(left.end, right.start, *tag);
                Fragment {
                    start: left.start,
                    end: right.end,
                }
            }
            IrKind::Star(_, tag, _) => {
                let inner = fragments.pop().expect("inner fragment");
                let result = self.endpoints();
                self.epsilon(result.start, result.end, *tag);
                self.epsilon(result.start, inner.start, *tag);
                self.epsilon(inner.end, result.end, *tag);
                self.epsilon(inner.end, inner.start, *tag);
                result
            }
            IrKind::Zero | IrKind::One | IrKind::Anchor(..) | IrKind::Class(..) => {
                unreachable!("leaf IR")
            }
        }
    }

    fn epsilon(&mut self, source: StateId, target: StateId, tag: Prov) {
        self.edge(
            source,
            Transition::Epsilon {
                target,
                tag: Some(tag),
            },
        );
    }
}

const fn assertion_holds(kind: AnchorKind, position: usize, full_len: usize) -> bool {
    match kind {
        AnchorKind::Start => position == 0,
        AnchorKind::End => position == full_len,
    }
}
