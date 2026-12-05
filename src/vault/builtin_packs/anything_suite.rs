//! Native built-in Anything & Craft skill pack uniting:
//! - `HKUDS/CLI-Anything` (`cli-anything`)
//! - `miqdadbadjuber/anti-slop` (`anti-slop`)
//! - `EL4CTEO/shrink-anything` (`shrink-anything`)
//! - `erkamyaman/safe-anything` (`safe-anything`)
//! - `erkamyaman/rea-games` (`rea-games`)
//! - `Egonex-AI/Understand-Anything` (`understand-anything`)
//! - `aguiarsc/wireframe-ui` (`wireframe-ui`)
//! - `mocasus/unprompted` (`unprompted`)
//! - `rob1-alt/ui-taste` (`ui-taste`)
//!
//! All skills live as standalone `.md` files under
//! `src/tools/minikit/builtin_skills/<slug>/SKILL.md` and compile natively via `include_str!`.

use crate::vault::builtin::BuiltinSkillDef;

pub const ANYTHING_SUITE_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "cli-anything",
        content: include_str!("../../tools/minikit/builtin_skills/cli-anything/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "anti-slop",
        content: include_str!("../../tools/minikit/builtin_skills/anti-slop/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "shrink-anything",
        content: include_str!("../../tools/minikit/builtin_skills/shrink-anything/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "safe-anything",
        content: include_str!("../../tools/minikit/builtin_skills/safe-anything/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "rea-games",
        content: include_str!("../../tools/minikit/builtin_skills/rea-games/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "understand-anything",
        content: include_str!("../../tools/minikit/builtin_skills/understand-anything/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "wireframe-ui",
        content: include_str!("../../tools/minikit/builtin_skills/wireframe-ui/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "unprompted",
        content: include_str!("../../tools/minikit/builtin_skills/unprompted/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "ui-taste",
        content: include_str!("../../tools/minikit/builtin_skills/ui-taste/SKILL.md"),
    },
];
