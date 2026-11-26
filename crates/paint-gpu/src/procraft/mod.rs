//! The one place where ProCraft source is copied into Graybox: what turns the brush files of other
//! painting apps into brushes, which lives in `procraft-core` (a crate Graybox does not depend
//! on). See each file's header, `NOTICE` and `docs/game/STATUS.md`.

// (kept in ProCraft's own formatting, so a copy of a newer ProCraft compares line for line)
#[rustfmt::skip]
pub(crate) mod files;
#[rustfmt::skip]
mod stand_ins;
