---
name: "humanizer"
description: "Core natural-prose editing superpower (blader/humanizer / Wikipedia Signs of AI Writing): automated AI-writing tell scanner via design_audit(action='humanize') eliminating negative-parallelism staging, inflation buzzwords, chatbot leftovers, em-dash/bold sprawl, and forced rule-of-three cadence."
category: "docs"
kind: "workflow"
globs: []
triggers: ["humanizer", "humanize", "remove ai writing", "ai writing patterns", "sound human", "de-ai prose", "wikipedia signs of ai writing", "natural prose", "rewrite naturally"]
allowed_tools: ["design_audit", "read_file", "write_file", "patch_file"]
always_apply: false
---

# Natural Human Prose Editor (`blader/humanizer`)

Backed natively by `minicode`'s zero-regex Wikipedia Signs-of-AI-Writing scanner: **`design_audit(action="humanize", text="..." | path="...")`**.

## 4-Step Humanization Workflow
1. **Scan Before Editing**: Run `design_audit(action="humanize", path="...")` (or pass inline `text`) to locate exact line numbers and triage findings into `REWRITE` (single strong tell) vs `CLUSTER` (dense stylistic pattern).
2. **Eliminate High-Signal AI Tells Immediately**:
   - **Staging / Negative Parallelism**: Cut *"It's not just X, it's Y"*, *"Here's the thing"*, *"Let that sink in"*, *"The catch?"* — state the concrete claim directly.
   - **Inflated Vocabulary**: Replace *delve, tapestry, testament to, pivotal, underscores, fostering, vibrant, myriad, ever-evolving, game-changer, seamless, synergy* with plain, specific domain verbs and numbers.
   - **Chatbot Leftovers**: Strip opening/closing filler (*"Great question!"*, *"Certainly!"*, *"In conclusion,"*, *"Hope this helps!"*, *"The future looks bright"*).
3. **Break Mechanical Formatting & Cadence**:
   - Cut stacked em-dashes (`—`) into crisp sentences or commas; strip mechanical bolding from ordinary prose; vary sentence length and list sizes instead of repeating formulaic three-item parallels (*"fast, simple, and reliable"*).
4. **Match Author Voice & Verify Clean**: Preserve 100% of factual meaning, code identifiers, and technical precision, mirror any provided author sample's cadence, and re-run `design_audit(action="humanize", ...)` until verdict is `NATURAL`.
