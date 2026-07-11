# regast

`regast` is a derivative-based regular-expression engine that exposes both the lossless pattern
AST and the complete derivation tree of a match. It currently performs whole-input matching and
supports literals, Unicode scalar-value character classes, alternation, concatenation, capturing
and non-capturing groups, and greedy or lazy repetitions.

```rust
use regast::{PtKind, Regast};

let regex = Regast::new("(a|b)*c")?;
let tree = regex.parse("abac")?;

assert_eq!(tree.flatten(), "abac");
assert_eq!(tree.group_all(1).len(), 3);
# Ok::<(), Box<dyn std::error::Error>>(())
```

The CLI prints each public representation:

```console
regast ast '(a|b)*c' --format json --shape tree
regast parse '(a|b)*c' abac --format sexpr --posix
regast check 'a+' aaa
regast trace 'a+b' aaab
```

Backreferences, lookaround, and anchors are deliberately outside the current regular-language
scope. `parse` always matches the entire input.

