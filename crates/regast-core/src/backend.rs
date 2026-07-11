#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backend {
    #[default]
    Derivative,
    Antimirov,
    TaggedNfa,
}
