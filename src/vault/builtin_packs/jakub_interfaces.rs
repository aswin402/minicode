//! Native built-in Design-Engineering Interface Suite from `jakubkrehel/skills` (16 skills):
//! - Cross-discipline review hub: `better-interface`
//! - 7 exact-value domain craft skills: `better-ui`, `better-motion`, `better-typography`,
//!   `better-colors`, `better-accessibility`, `better-layout`, `better-writing`
//! - 8 specialized engineering workflows: `interface-review`, `explain-interface`,
//!   `build-design`, `state-machine`, `variant`, `break`, `afk`, `upskill`
//!
//! All 16 skills live as real standalone `.md` files under
//! `src/tools/minikit/builtin_skills/<slug>/SKILL.md` and compile natively via `include_str!`.

use crate::vault::builtin::BuiltinSkillDef;

pub const JAKUB_INTERFACES_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "better-interface",
        content: include_str!("../../tools/minikit/builtin_skills/better-interface/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "better-ui",
        content: include_str!("../../tools/minikit/builtin_skills/better-ui/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "better-motion",
        content: include_str!("../../tools/minikit/builtin_skills/better-motion/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "better-typography",
        content: include_str!("../../tools/minikit/builtin_skills/better-typography/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "better-colors",
        content: include_str!("../../tools/minikit/builtin_skills/better-colors/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "better-accessibility",
        content: include_str!("../../tools/minikit/builtin_skills/better-accessibility/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "better-layout",
        content: include_str!("../../tools/minikit/builtin_skills/better-layout/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "better-writing",
        content: include_str!("../../tools/minikit/builtin_skills/better-writing/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "interface-review",
        content: include_str!("../../tools/minikit/builtin_skills/interface-review/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "explain-interface",
        content: include_str!("../../tools/minikit/builtin_skills/explain-interface/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "build-design",
        content: include_str!("../../tools/minikit/builtin_skills/build-design/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "state-machine",
        content: include_str!("../../tools/minikit/builtin_skills/state-machine/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "variant",
        content: include_str!("../../tools/minikit/builtin_skills/variant/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "break",
        content: include_str!("../../tools/minikit/builtin_skills/break/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "afk",
        content: include_str!("../../tools/minikit/builtin_skills/afk/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "upskill",
        content: include_str!("../../tools/minikit/builtin_skills/upskill/SKILL.md"),
    },
];
