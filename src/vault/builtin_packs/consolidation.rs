//! Canonical 12-Domain Built-in Skill Consolidation & Alias-to-Section Registry.
//!
//! Consolidates the raw multi-repository built-in skill packs (239 fragmented micro-skills)
//! into 73 orthogonal, section-structured canonical skills across 12 clean domains:
//! `frontend`, `motion-creative`, `mobile`, `backend`, `data-ml`, `testing`, `security`,
//! `devops`, `browser-web`, `architecture`, `docs`, and `workflow`.
//!
//! - Exact 1:1 stack/framework Reference skills (`react`, `nextjs`, `fastapi`, `postgres`, etc.)
//!   stay crisp and standalone so set-theoretic stack detection ($S_{\text{id}}(d) \subseteq T_{\text{pkg}}$)
//!   never produces false positives.
//! - Standing `always_apply` core protocols (`ask-user-inquiry`, `todo-planning`, `using-minipower`,
//!   `verification-before-completion`, `karpathy-guidelines`) stay compact and independent in Zone 0.
//! - All overlapping multi-file suites (`gsap-*`, `impeccable-*`, `better-*`, `openmotion-*`,
//!   `remotion-*`, `caveman-*`, `ponytail-*`, UI design/anti-slop, planning/orchestration,
//!   debugging/TDD/review, Rust craft, security, docs) are merged algorithmically via
//!   [`crate::vault::compiler::SkillCompiler::merge_skill_family`], deduplicating redundant sections
//!   with TF-IDF cosine + Sørensen–Dice overlap while preserving every unique section and mapping
//!   all 239 legacy slugs to their canonical skill + exact `## Section`.

use crate::vault::compiler::{canonical_domain_family, CanonicalFamilySpec, SkillCompiler};
use crate::vault::models::VaultSkill;
use std::collections::{HashMap, HashSet};

/// Declarative consolidation group merging related micro-skills into one canonical skill.
pub struct CanonicalFamilyGroup {
    pub canonical_name: &'static str,
    pub domain: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub kind_override: Option<&'static str>,
    /// Ordered raw skill slugs to merge (index 0 is the primary anchor).
    pub members: &'static [&'static str],
}

/// Output of consolidating the raw built-in catalog into canonical domain skills.
#[derive(Debug, Clone)]
pub struct ConsolidatedBuiltinCatalog {
    pub skills: Vec<VaultSkill>,
    pub alias_to_canonical: HashMap<String, String>,
    pub alias_to_section: HashMap<String, String>,
    pub raw_skill_count: usize,
    pub duplicate_sections_merged: usize,
}

/// Summary telemetry for built-in catalog consolidation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinConsolidationStats {
    pub raw_skill_count: usize,
    pub canonical_skill_count: usize,
    pub alias_count: usize,
    pub duplicate_sections_merged: usize,
}

/// Canonical family merge table covering all overlapping suites across the 8 engineering domains.
pub const CANONICAL_SKILL_FAMILIES: &[CanonicalFamilyGroup] = &[
    // =========================================================================
    // 1. FRONTEND DOMAIN (89 raw -> 20 canonical: 9 merged hubs + 11 exact stack refs)
    // =========================================================================
    CanonicalFamilyGroup {
        canonical_name: "frontend-design",
        domain: "frontend",
        category: "frontend",
        description: "Canonical frontend visual design, DESIGN.md tokens, taste dials, multi-direction UI exploration, accessible forms, layered neutral shadows, editorial grids, brand/theme systems, Figma implementation, and hallmark landing page architecture.",
        kind_override: Some("workflow"),
        members: &[
            "frontend-design",
            "ui-ux-pro-max",
            "design-taste-frontend",
            "high-end-visual-design",
            "minimalist-ui",
            "design-md",
            "design-artifact",
            "theme-factory",
            "brand-guidelines",
            "hallmark",
            "ui-taste",
            "unprompted",
            "build-design",
            "better-web-ui",
            "beautiful-shadows",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "ui-audit-and-anti-slop",
        domain: "frontend",
        category: "ui-styling",
        description: "Canonical UI quality auditing, anti-slop defect elimination, Impeccable critique/extract/harden/steer/adapt workflows, senior quantitative design review, official shadcn/ui primitive composition, front-end checklists, and existing project redesign.",
        kind_override: Some("workflow"),
        members: &[
            "impeccable",
            "impeccable-audit",
            "impeccable-critique",
            "impeccable-extract",
            "impeccable-harden",
            "impeccable-steer",
            "impeccable-adapt",
            "design-review",
            "shadcn",
            "anti-slop",
            "unslop-anything",
            "frontend-checklist",
            "shadcn-improve",
            "redesign-existing-projects",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "better-interface",
        domain: "frontend",
        category: "ui-styling",
        description: "Precision UI craftsmanship & design engineering across concentric geometry, custom easing & spring physics (emil-design-eng), typography, OKLCH color ramps, WCAG 2.2 accessibility, RTL/container layout, UX microcopy, diff review, state workbenches, and variants.",
        kind_override: Some("workflow"),
        members: &[
            "better-interface",
            "better-ui",
            "better-motion",
            "better-typography",
            "better-colors",
            "better-accessibility",
            "better-layout",
            "better-writing",
            "interface-review",
            "explain-interface",
            "state-machine",
            "variant",
            "emil-design-eng",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "gsap",
        domain: "motion-creative",
        category: "motion-creative",
        description: "Complete GSAP animation engineering: core tweens, ScrollTrigger pinning/scrub, timelines, React/useGSAP & framework integration, plugins, GPU performance, and utility methods.",
        kind_override: Some("reference"),
        members: &[
            "gsap",
            "gsap-scrolltrigger",
            "gsap-timeline",
            "gsap-react",
            "gsap-frameworks",
            "gsap-plugins",
            "gsap-performance",
            "gsap-utils",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "openmotion",
        domain: "motion-creative",
        category: "creative",
        description: "OpenMotion procedural animation studio: core choreography, motion design, director storyboarding, interactive game motion, production pipelines, and motion recreation.",
        kind_override: Some("reference"),
        members: &[
            "openmotion",
            "openmotion-design",
            "openmotion-director",
            "openmotion-game",
            "openmotion-production",
            "openmotion-recreate",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "remotion",
        domain: "motion-creative",
        category: "creative",
        description: "Programmable video & motion graphics with Remotion (captions, maps, markup, rendering, SaaS demos), explainer videos, data animations, Manim math visuals, and Slack GIFs.",
        kind_override: Some("reference"),
        members: &[
            "remotion",
            "remotion-captions",
            "remotion-maps",
            "remotion-markup",
            "remotion-render",
            "remotion-saas",
            "explainer-video",
            "data-animation",
            "manim-animation",
            "slack-gif-creator",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "web-motion-and-3d",
        domain: "motion-creative",
        category: "creative",
        description: "Interactive web motion physics, animation audits (improve-animations), Apple WWDC fluid interfaces (apple-design), micro-interactions, kinetic typography, Lottie, seamless loops, 3D scroll-world dioramas, WebGL shaders, canvas posters, and p5.js algorithmic art.",
        kind_override: Some("reference"),
        members: &[
            "motion",
            "motion-design-fundamentals",
            "web-micro-interactions",
            "improve-animations",
            "apple-design",
            "kinetic-typography",
            "lottie-motion-design",
            "seamless-loop-motion",
            "scroll-world",
            "webgl-shaders",
            "canvas-design",
            "algorithmic-art",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "html-prototyping",
        domain: "frontend",
        category: "frontend",
        description: "Semantic HTML engineering, rapid interactive HTML prototypes, low-fidelity wireframes, web artifacts, and live website reverse-engineering/cloning with visual QA.",
        kind_override: Some("workflow"),
        members: &[
            "html",
            "html-prototype",
            "html-wireframe",
            "wireframe-ui",
            "clone-website",
            "web-artifacts-builder",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "data-visualization-and-icons",
        domain: "frontend",
        category: "ui-styling",
        description: "Interactive D3.js data visualizations, custom product-matched SVG icon sets & stickers (ronykax/skills, Kubai icons), and OKLCH shadcn themes.",
        kind_override: Some("reference"),
        members: &["d3-visualization", "kubai-icons", "ronykax-visual-assets"],
    },
    // =========================================================================
    // 2. BACKEND DOMAIN (31 raw -> 24 canonical: 3 merged hubs + 21 exact stack refs)
    // =========================================================================
    CanonicalFamilyGroup {
        canonical_name: "rust-engineering",
        domain: "backend",
        category: "rust",
        description: "Idiomatic Rust engineering: Tokio async systems, Beautiful Rust ownership/API best practices, soundness & clippy reviews, tests-first C/Python porting, and parity-first incremental Rust migration.",
        kind_override: Some("runtime"),
        members: &[
            "rust-tokio",
            "rust-best-practices",
            "rust-review",
            "rust-port",
            "rust-anything",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "api-architecture",
        domain: "backend",
        category: "api-architecture",
        description: "API architecture & contract design across REST/OpenAPI, GraphQL schemas/resolvers, and realtime WebSocket protocols.",
        kind_override: Some("reference"),
        members: &["api-designer", "graphql", "websocket"],
    },
    CanonicalFamilyGroup {
        canonical_name: "ai-sdk-and-mcp",
        domain: "backend",
        category: "backend",
        description: "Building AI applications with the Anthropic Claude API SDK and Model Context Protocol (MCP) tool servers.",
        kind_override: Some("reference"),
        members: &["claude-api", "mcp-builder"],
    },
    // =========================================================================
    // 3. TESTING DOMAIN (29 raw -> 6 canonical: 5 merged hubs + verification-before-completion)
    // =========================================================================
    CanonicalFamilyGroup {
        canonical_name: "tdd-workflow",
        domain: "testing",
        category: "testing",
        description: "Test-Driven Development (red-green-refactor), vertical slices, comprehensive test architecture, condition-based async waiting, and verify-and-stop discipline.",
        kind_override: Some("workflow"),
        members: &[
            "tdd-workflow",
            "tdd-vertical-slices",
            "test-master",
            "condition-based-waiting",
            "verify-and-stop",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "systematic-debugging",
        domain: "testing",
        category: "debugging",
        description: "Evidence-first systematic debugging, backward root-cause tracing, investigate-first discipline, adversarial component stress-breaking, and MiniPower workflow diagnostics.",
        kind_override: Some("workflow"),
        members: &[
            "systematic-debugging",
            "root-cause-tracing",
            "debugging-wizard",
            "investigate-first",
            "diagnosing-minipower",
            "break",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "mini-review",
        domain: "testing",
        category: "quality",
        description: "Precision code review (`power_review`), requesting & receiving structured code reviews, and pre-mortem / red-team critique (`the-fool`).",
        kind_override: Some("workflow"),
        members: &[
            "mini-review",
            "requesting-code-review",
            "receiving-code-review",
            "the-fool",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "safe-refactoring",
        domain: "testing",
        category: "quality",
        description: "Minimalist code simplification, Ponytail complexity auditing & debt reduction, surgical diffs, deduplication (`shrink-anything`), lean builds, and zero-regression migrations.",
        kind_override: Some("workflow"),
        members: &[
            "ponytail",
            "ponytail-audit",
            "ponytail-debt",
            "ponytail-gain",
            "ponytail-review",
            "safe-refactor",
            "surgical-patch",
            "shrink-anything",
            "lean-build",
            "migration",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "browser-e2e-qa",
        domain: "testing",
        category: "frontend-e2e",
        description: "End-to-end web application testing with Playwright, automated webapp verification, and MiniBrowse visual QA auditing.",
        kind_override: Some("workflow"),
        members: &["playwright", "webapp-testing", "minibrowse-visual-qa"],
    },
    // =========================================================================
    // 4. SECURITY DOMAIN (4 raw -> 2 canonical: security-audit + skillspector)
    // =========================================================================
    CanonicalFamilyGroup {
        canonical_name: "security-audit",
        domain: "security",
        category: "security",
        description: "Deep application security auditing, OWASP threat modeling, secure coding guardrails, and exploit-verified remediation (`safe-anything`).",
        kind_override: Some("workflow"),
        members: &["security-audit", "secure-code-guardian", "safe-anything"],
    },
    // =========================================================================
    // 5. DEVOPS DOMAIN (6 raw -> 4 canonical: docker, cloud-architecture, kubernetes, terraform)
    // =========================================================================
    CanonicalFamilyGroup {
        canonical_name: "docker",
        domain: "devops",
        category: "devops",
        description: "Containerization best practices with multi-stage Docker builds, Compose, and CI/CD delivery pipelines.",
        kind_override: Some("reference"),
        members: &["docker", "devops-cicd"],
    },
    CanonicalFamilyGroup {
        canonical_name: "cloud-architecture",
        domain: "devops",
        category: "infrastructure",
        description: "Cloud architecture design, AWS infrastructure services, reliability patterns, and cost-aware deployment topologies.",
        kind_override: Some("workflow"),
        members: &["aws-cloud", "cloud-architect"],
    },
    // =========================================================================
    // 6. DATA-ML DOMAIN (5 raw -> 2 canonical)
    // =========================================================================
    CanonicalFamilyGroup {
        canonical_name: "llm-engineering",
        domain: "data-ml",
        category: "data-ml",
        description: "Production LLM systems architecture, prompt engineering, evaluation harnesses, 5-pillar AI agent alignment assurance (`behavioral-assurance`), and model fine-tuning workflows.",
        kind_override: Some("workflow"),
        members: &[
            "prompt-engineer",
            "llm-architect",
            "fine-tuning-expert",
            "behavioral-assurance",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "data-ml",
        domain: "data-ml",
        category: "data-ml",
        description: "Data engineering, ML pipelines, feature workflows, and Apache Spark distributed processing.",
        kind_override: Some("reference"),
        members: &["data-ml", "spark-engineer"],
    },
    // =========================================================================
    // 7. ARCHITECTURE DOMAIN (56 raw -> 12 canonical: 8 merged hubs + 4 standing core protocols)
    // =========================================================================
    CanonicalFamilyGroup {
        canonical_name: "software-architecture",
        domain: "architecture",
        category: "architecture",
        description: "Software architecture design, codebase modularity, domain modeling, assumption alignment (`common-ground`), and unfamiliar codebase onboarding graphs (`understand-anything`).",
        kind_override: Some("workflow"),
        members: &[
            "architecture-designer",
            "codebase-design",
            "domain-modeling",
            "improve-codebase-architecture",
            "common-ground",
            "understand-anything",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "planning-and-specs",
        domain: "architecture",
        category: "planning",
        description: "Structured requirements discovery (`brainstorming`, `grill-me`), SpecKit/PRD authoring, vertical issue decomposition, persistent planning files, and disciplined plan execution.",
        kind_override: Some("workflow"),
        members: &[
            "writing-plans",
            "executing-plans",
            "planning-with-files",
            "html-plan",
            "speckit",
            "to-spec",
            "to-issues",
            "brainstorming",
            "grill-me",
            "wayfinder",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "multi-agent-orchestration",
        domain: "workflow",
        category: "orchestrator",
        description: "Parallel multi-agent execution via MiniPub teams, DAG orchestration, git worktree isolation, branch completion, and cross-session handoffs.",
        kind_override: Some("workflow"),
        members: &[
            "async-dag-orchestration",
            "dispatching-parallel-agents",
            "subagent-driven-development",
            "minipubs-delegation",
            "using-git-worktrees",
            "finishing-a-development-branch",
            "handoff",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "minicode-platform",
        domain: "workflow",
        category: "orchestrator",
        description: "MiniCode platform orchestration: MiniKit stack scaffolding, MiniTask process management, AST CodeGraph navigation, agentic best practices, unattended overnight runs (`afk`), and workspace organization.",
        kind_override: Some("workflow"),
        members: &[
            "minikit-scaffolding",
            "minitask-runtime",
            "ast-codegraph-navigation",
            "agentic-best-practices",
            "afk",
            "i-have-adhd",
            "file-organizer",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "browser-automation",
        domain: "browser-web",
        category: "browser",
        description: "MiniBrowse session spaces, human-in-the-loop authentication, structured web extraction, parallel last-30-days community/developer recency signal research, and web-to-skill foraging.",
        kind_override: Some("workflow"),
        members: &[
            "minibrowse-spaces",
            "browser-hitl-auth",
            "structured-web-extract",
            "recency-signal-research",
            "skill-forge-web",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "evidence-and-performance",
        domain: "architecture",
        category: "architecture",
        description: "Reverse-engineering evidence ledgers (`rea-evidence-engineering`, `rea-games`), benchmark-proven hotspot optimization (`fast-anything`), BLA hardening, and agent-native CLI harnesses (`cli-anything`).",
        kind_override: Some("workflow"),
        members: &[
            "rea-evidence-engineering",
            "rea-games",
            "fast-anything",
            "bla-hardening",
            "cli-anything",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "caveman",
        domain: "workflow",
        category: "efficiency",
        description: "Ultra-concise technical communication modes (`caveman`, `ultracave`, `megacave`, `cavecrew`) and terse commit, review, exploration, compression, and learning workflows.",
        kind_override: Some("workflow"),
        members: &[
            "caveman",
            "ultracave",
            "megacave",
            "cavecrew",
            "caveman-explore",
            "caveman-commit",
            "caveman-review",
            "caveman-compress",
            "caveman-learn",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "skill-authoring",
        domain: "workflow",
        category: "workflow",
        description: "Authoring, testing, discovering, and self-improving MiniVault skills (`skill-creator`, `writing-skills`, `skill-seeker`, `upskill`).",
        kind_override: Some("workflow"),
        members: &["skill-creator", "writing-skills", "skill-seeker", "upskill"],
    },
    // =========================================================================
    // 8. DOCS DOMAIN (19 raw -> 3 canonical)
    // =========================================================================
    CanonicalFamilyGroup {
        canonical_name: "office-documents",
        domain: "docs",
        category: "docs",
        description: "Creating, editing, and analyzing Office and binary documents: Word (`.docx`), PDF (`.pdf`), PowerPoint (`.pptx`), and Excel spreadsheets (`.xlsx`).",
        kind_override: Some("workflow"),
        members: &["docx", "pdf", "pptx", "xlsx"],
    },
    CanonicalFamilyGroup {
        canonical_name: "technical-writing",
        domain: "docs",
        category: "docs",
        description: "High-signal technical writing: READMEs, changelogs, doc co-authoring, prose humanization, one-pagers, internal comms, research essays, Markdown/EPUB publishing, and meeting synthesis.",
        kind_override: Some("workflow"),
        members: &[
            "awesome-readme",
            "changelog-generator",
            "doc-coauthoring",
            "humanizer",
            "internal-comms",
            "one-pager",
            "teach",
            "content-research-writer",
            "markdowner",
            "markdown-to-epub",
            "meeting-insights-analyzer",
        ],
    },
    CanonicalFamilyGroup {
        canonical_name: "diagrams-and-visual-docs",
        domain: "docs",
        category: "docs",
        description: "Architecture & technical visual documentation: Mermaid/SVG diagrams, draw.io schematics, interactive HTML diagrams, and visual-first explainers.",
        kind_override: Some("reference"),
        members: &[
            "diagram-design",
            "drawio-diagram",
            "html-diagram",
            "big-pics-little-words",
        ],
    },
];

/// Consolidates raw parsed built-in skills into the canonical 8-domain catalog, preserving every
/// standalone stack reference skill and standing core protocol while deduplicating merged families.
#[must_use]
pub fn consolidate_builtin_skills(raw_skills: Vec<VaultSkill>) -> ConsolidatedBuiltinCatalog {
    let raw_skill_count = raw_skills.len();
    let mut by_name: HashMap<String, VaultSkill> = HashMap::with_capacity(raw_skill_count);
    let mut raw_order: Vec<String> = Vec::with_capacity(raw_skill_count);
    for skill in raw_skills {
        let lower = skill.name.trim().to_ascii_lowercase();
        if !by_name.contains_key(&lower) {
            raw_order.push(lower.clone());
        }
        by_name.insert(lower, skill);
    }

    let mut consumed: HashSet<String> = HashSet::new();
    let mut consolidated: Vec<VaultSkill> = Vec::new();
    let mut alias_to_canonical: HashMap<String, String> = HashMap::new();
    let mut alias_to_section: HashMap<String, String> = HashMap::new();
    let mut duplicate_sections_merged = 0usize;

    // 1. Merge every declared canonical skill family via algorithmic section deduplication
    for family in CANONICAL_SKILL_FAMILIES {
        let mut members: Vec<VaultSkill> = Vec::with_capacity(family.members.len());
        for &slug in family.members {
            let lower = slug.to_ascii_lowercase();
            if let Some(skill) = by_name.get(&lower) {
                members.push(skill.clone());
                consumed.insert(lower);
            }
        }
        if members.is_empty() {
            continue;
        }
        let spec = CanonicalFamilySpec {
            canonical_name: family.canonical_name,
            domain: family.domain,
            category: family.category,
            description: family.description,
            kind_override: family.kind_override,
        };
        if let Some(merged) = SkillCompiler::merge_skill_family(&spec, &members) {
            duplicate_sections_merged =
                duplicate_sections_merged.saturating_add(merged.duplicate_sections_merged);
            let canon_name = merged.skill.name.clone();
            for alias in &merged.skill.frontmatter.aliases {
                alias_to_canonical.insert(alias.to_ascii_lowercase(), canon_name.clone());
            }
            for (alias, heading) in merged.alias_sections {
                alias_to_section.insert(alias.to_ascii_lowercase(), heading);
            }
            consolidated.push(merged.skill);
        }
    }

    // 2. Keep all remaining standalone skills (exact 1:1 stack references + standing core protocols)
    //    with explicit normalized 8-domain family metadata so zero skills leak into `"general"`.
    for lower in raw_order {
        if consumed.contains(&lower) {
            continue;
        }
        if let Some(mut skill) = by_name.remove(&lower) {
            let domain = canonical_domain_family(skill.category());
            if skill.frontmatter.domain.is_none() && domain != "general" {
                skill.frontmatter.domain = Some(domain.to_string());
            }
            for alias in &skill.frontmatter.aliases {
                alias_to_canonical
                    .insert(alias.to_ascii_lowercase(), skill.name.to_ascii_lowercase());
            }
            consolidated.push(skill);
        }
    }

    consolidated.sort_by(|a, b| {
        a.domain_family()
            .cmp(b.domain_family())
            .then_with(|| a.name.cmp(&b.name))
    });

    ConsolidatedBuiltinCatalog {
        skills: consolidated,
        alias_to_canonical,
        alias_to_section,
        raw_skill_count,
        duplicate_sections_merged,
    }
}
