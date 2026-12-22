use crate::value::layout::Layout;

/// What the second word of a pointer to a value whose type states no size says of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondWord {
    /// How many values, each of this layout, stand there: a slice's, or a text's bytes.
    Count(Layout),
    /// Its table, which holds the layout.
    Table,
}
