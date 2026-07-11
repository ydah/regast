use crate::{IrId, IrKind, IrPool};

pub fn deriv(pool: &mut IrPool, root: IrId, c: char) -> IrId {
    if let Some(id) = pool.deriv_memo.get(&(root, c)) {
        return *id;
    }
    let kind = pool.kind(root).clone();
    let result = match kind {
        IrKind::Zero | IrKind::One => pool.zero(),
        IrKind::Class(set, _) => {
            if pool.get_class_set(set).contains(c) {
                pool.one()
            } else {
                pool.zero()
            }
        }
        IrKind::Alt(left, right, prov, ordered) => {
            let left = deriv(pool, left, c);
            let right = deriv(pool, right, c);
            pool.alt(left, right, prov, ordered)
        }
        IrKind::Seq(left, right, prov) => {
            let left_deriv = deriv(pool, left, c);
            let sequence = pool.seq(left_deriv, right, prov);
            if pool.nullable(left) {
                let right_deriv = deriv(pool, right, c);
                if pool.prefers_empty(left) {
                    pool.alt(right_deriv, sequence, prov, false)
                } else {
                    pool.alt(sequence, right_deriv, prov, false)
                }
            } else {
                sequence
            }
        }
        IrKind::Star(inner, prov, _) => {
            let derivative = deriv(pool, inner, c);
            pool.seq(derivative, root, prov)
        }
    };
    pool.deriv_memo.insert((root, c), result);
    result
}

#[cfg(test)]
mod tests {
    use regast_syntax::ClassSet;

    use super::*;
    use crate::Prov;

    #[test]
    fn derivative_definitions_hold_for_atoms_and_star() {
        let mut pool = IrPool::new();
        let set_id = pool.class_set(ClassSet::singleton('a'));
        let atom = pool.class(set_id, Prov::Synth(regast_syntax::NodeId(0)));
        assert_eq!(deriv(&mut pool, atom, 'a'), pool.one());
        assert_eq!(deriv(&mut pool, atom, 'b'), pool.zero());
        let star = pool.star(atom, Prov::Synth(regast_syntax::NodeId(0)), true);
        let derivative = deriv(&mut pool, star, 'a');
        assert!(matches!(pool.kind(derivative), IrKind::Seq(_, id, _) if *id == star));
    }
}
