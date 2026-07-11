# regast

`regast` is a regular-expression analysis engine that exposes both the lossless pattern
AST and the complete derivation tree of a match. It currently performs whole-input matching and
supports literals, Unicode scalar-value character classes, alternation, concatenation, capturing
and non-capturing groups, and greedy or lazy repetitions.

```rust
use regast::Regast;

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
regast find '^a|ab+$' zabbb --backend antimirov
regast parse '^([ab]+)$' abba --backend tagged-nfa
regast check 'a+' aaa
regast trace 'a+b' aaab
```

Backreferences and lookaround are deliberately outside the regular-language scope. `parse`
matches the entire input, while `find_parse` and `regast find` return the leftmost-longest match.
`^` and `$` are evaluated against the boundaries of the full input. Matching and search can use
the Brzozowski derivative, Antimirov partial-derivative, or provenance-tagged Thompson NFA
backend. All three preserve the same parse-tree and disambiguation semantics.
Antimirov and tagged-NFA parsing reconstruct typed values through a bounded IR chart and do not
fall back to Brzozowski derivatives.

