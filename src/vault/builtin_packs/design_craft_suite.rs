//! Built-in Design Craft, Interaction Physics & UI System Pack:
//! - `aladicf/better-web-ui` (`better-web-ui`)
//! - `ronykax/skills` (`ronykax-visual-assets`)
//! - `emilkowalski/skills` (`emil-design-eng`, `improve-animations`, `apple-design`)
//! - `MengTo/Skills` (`beautiful-shadows`)
//! - `meta/astryx` (`astryx`)
//! - `superfuture/design-review` (`design-review`)
//! - `pbakaus/adapt` (`impeccable-adapt`)
//! - `shadcn-ui/shadcn` (`shadcn`)
//!
//! All skills reside as native `SKILL.md` manuals under
//! `src/tools/minikit/builtin_skills/<slug>/SKILL.md` and compile cleanly via `include_str!`.

use crate::vault::builtin::BuiltinSkillDef;

pub const DESIGN_CRAFT_SUITE_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "better-web-ui",
        content: include_str!("../../tools/minikit/builtin_skills/better-web-ui/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "ronykax-visual-assets",
        content: include_str!("../../tools/minikit/builtin_skills/ronykax-visual-assets/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "emil-design-eng",
        content: include_str!("../../tools/minikit/builtin_skills/emil-design-eng/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "improve-animations",
        content: include_str!("../../tools/minikit/builtin_skills/improve-animations/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "apple-design",
        content: include_str!("../../tools/minikit/builtin_skills/apple-design/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "beautiful-shadows",
        content: include_str!("../../tools/minikit/builtin_skills/beautiful-shadows/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "astryx",
        content: include_str!("../../tools/minikit/builtin_skills/astryx/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "design-review",
        content: include_str!("../../tools/minikit/builtin_skills/design-review/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "impeccable-adapt",
        content: include_str!("../../tools/minikit/builtin_skills/impeccable-adapt/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "shadcn",
        content: include_str!("../../tools/minikit/builtin_skills/shadcn/SKILL.md"),
    },
];
