//! Native built-in Web Craft, Scroll Cinematic & Website Cloning skill pack uniting:
//! - `Nutlope/hallmark` (`hallmark` v2.0 anti-AI-slop Floor & job-driven design)
//! - `oso95/scroll-world` (`scroll-world` continuous 3D scroll-scrubbed fly-through pipeline)
//! - `JCodesMore/ai-website-cloner-template` (`clone-website` live reconnaissance & visual QA)
//!
//! All skills are stored as real standalone `.md` files under
//! `src/tools/minikit/builtin_skills/<slug>/SKILL.md` and compiled natively via `include_str!`.

use crate::vault::builtin::BuiltinSkillDef;

pub const WEB_CRAFT_PACK_SKILLS: &[BuiltinSkillDef] = &[
    BuiltinSkillDef {
        name: "hallmark",
        content: include_str!("../../tools/minikit/builtin_skills/hallmark/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "scroll-world",
        content: include_str!("../../tools/minikit/builtin_skills/scroll-world/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "clone-website",
        content: include_str!("../../tools/minikit/builtin_skills/clone-website/SKILL.md"),
    },
];
