/// A Bethesda game profile used to choose texture optimization defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    Tes3,
    Tes4,
    Fnv,
    Sle,
    Sse,
    Fo4,
    Starfield,
    Custom,
}
