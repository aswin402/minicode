//! Modular built-in skill packs registered into MiniVault & MiniKit.
//!
//! Keeps [`crate::vault::builtin`] lean and maintainable while surfacing all curated
//! multi-repository skill packs through a single declarative slice table.

pub mod composio;
pub mod fullstack;
pub mod gsap;

use crate::vault::builtin::BuiltinSkillDef;

/// Declarative registry of all modular built-in skill packs automatically merged into
/// [`crate::vault::builtin::get_all_builtin_skills`].
pub const ALL_PACK_SKILLS: &[&[BuiltinSkillDef]] = &[
    gsap::GSAP_PACK_SKILLS,
    fullstack::FULLSTACK_PACK_SKILLS,
    composio::COMPOSIO_PACK_SKILLS,
];
