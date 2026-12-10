//! Modular built-in skill packs registered into MiniVault & MiniKit.
//!
//! Keeps [`crate::vault::builtin`] lean and maintainable while surfacing all curated
//! multi-repository skill packs through a single declarative slice table.

pub mod anything_suite;
pub mod composio;
pub mod consolidation;
pub mod core_superpowers;
pub mod design_craft_suite;
pub mod diagrams_icons;
pub mod effective_html;
pub mod fullstack;
pub mod gsap;
pub mod impeccable;
pub mod jakub_interfaces;
pub mod mattpocock;
pub mod motion_skills;
pub mod motion_video;
pub mod openmotion;
pub mod rust_craft;
pub mod taste;
pub mod web_craft;

use crate::vault::builtin::BuiltinSkillDef;

/// Declarative registry of all modular built-in skill packs automatically merged into
/// [`crate::vault::builtin::get_all_builtin_skills`].
pub const ALL_PACK_SKILLS: &[&[BuiltinSkillDef]] = &[
    gsap::GSAP_PACK_SKILLS,
    fullstack::FULLSTACK_PACK_SKILLS,
    composio::COMPOSIO_PACK_SKILLS,
    effective_html::EFFECTIVE_HTML_PACK_SKILLS,
    taste::TASTE_PACK_SKILLS,
    openmotion::OPENMOTION_PACK_SKILLS,
    mattpocock::MATTPOCOCK_PACK_SKILLS,
    impeccable::IMPECCABLE_PACK_SKILLS,
    motion_skills::MOTION_SKILLS_PACK,
    motion_video::MOTION_VIDEO_PACK_SKILLS,
    diagrams_icons::DIAGRAMS_ICONS_PACK_SKILLS,
    core_superpowers::CORE_SUPERPOWERS_PACK_SKILLS,
    rust_craft::RUST_CRAFT_PACK_SKILLS,
    web_craft::WEB_CRAFT_PACK_SKILLS,
    jakub_interfaces::JAKUB_INTERFACES_PACK_SKILLS,
    anything_suite::ANYTHING_SUITE_PACK_SKILLS,
    design_craft_suite::DESIGN_CRAFT_SUITE_PACK_SKILLS,
];
