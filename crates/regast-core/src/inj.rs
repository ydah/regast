use crate::{IrId, IrKind, IrPool, Value, mkeps::mkeps};

pub fn inj(pool: &mut IrPool, root: IrId, c: char, value: Value) -> Value {
    match (pool.kind(root).clone(), value) {
        (IrKind::Class(..), Value::Empty) => Value::Char(c),
        (IrKind::Alt(left, _, _), Value::Left(value)) => {
            Value::Left(Box::new(inj(pool, left, c, *value)))
        }
        (IrKind::Alt(_, right, _), Value::Right(value)) => {
            Value::Right(Box::new(inj(pool, right, c, *value)))
        }
        (IrKind::Seq(left, _, _), Value::Seq(first, second)) => {
            Value::Seq(Box::new(inj(pool, left, c, *first)), second)
        }
        (IrKind::Seq(left, _, _), Value::Left(sequence)) => {
            let Value::Seq(first, second) = *sequence else {
                unreachable!("left sequence derivative must contain Seq")
            };
            Value::Seq(Box::new(inj(pool, left, c, *first)), second)
        }
        (IrKind::Seq(left, right, _), Value::Right(value)) => Value::Seq(
            Box::new(mkeps(pool, left)),
            Box::new(inj(pool, right, c, *value)),
        ),
        (IrKind::Star(inner, _), Value::Seq(first, rest)) => {
            let Value::Stars(mut values) = *rest else {
                unreachable!("star derivative must end in Stars")
            };
            values.insert(0, inj(pool, inner, c, *first));
            Value::Stars(values)
        }
        _ => unreachable!("value is not typed by derivative"),
    }
}
