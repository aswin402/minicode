//! Native built-in Rust Craft & Parity-First Migration skill pack uniting:
//! - `morganlinton/BeautifulRust` (`rust-best-practices`, `rust-review`, `rust-port`)
//! - `erkamyaman/rust-anything` (`rust-anything` incremental migration & hot-loop batching)
//!
//! All skills are stored as real standalone `.md` files under
//! `src/tools/minikit/builtin_skills/<slug>/SKILL.md` and compiled natively via `include_str!`.

use crate::vault::builtin::BuiltinSkillDef;

pub const RUST_CRAFT_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "rust-best-practices",
        content: include_str!("../../tools/minikit/builtin_skills/rust-best-practices/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "rust-review",
        content: include_str!("../../tools/minikit/builtin_skills/rust-review/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "rust-port",
        content: include_str!("../../tools/minikit/builtin_skills/rust-port/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "rust-anything",
        content: include_str!("../../tools/minikit/builtin_skills/rust-anything/SKILL.md"),
    },
];
