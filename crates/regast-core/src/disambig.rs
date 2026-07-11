#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Disambiguation {
    #[default]
    Posix,
    Greedy,
}
