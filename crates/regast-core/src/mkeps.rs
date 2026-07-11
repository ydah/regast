use crate::{IrId, IrKind, IrPool, Value};

pub fn mkeps(pool: &mut IrPool, root: IrId) -> Value {
    debug_assert!(pool.nullable(root));
    match pool.kind(root).clone() {
        IrKind::One => Value::Empty,
        IrKind::Alt(left, right, _, _) => {
            if pool.nullable(left) {
                Value::Left(Box::new(mkeps(pool, left)))
            } else {
                Value::Right(Box::new(mkeps(pool, right)))
            }
        }
        IrKind::Seq(left, right, _) => {
            Value::Seq(Box::new(mkeps(pool, left)), Box::new(mkeps(pool, right)))
        }
        IrKind::Star(..) => Value::Stars(Vec::new()),
        IrKind::Zero | IrKind::Class(..) => unreachable!("mkeps requires nullable IR"),
    }
}
