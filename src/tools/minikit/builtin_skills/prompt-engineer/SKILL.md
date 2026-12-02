---
name: "prompt-engineer"
description: "Systematic LLM prompt engineering & evaluation discipline (Jeffallan/claude-skills prompt-engineer): explicit contracts, structured JSON schemas, calibrated few-shot examples, untrusted-input boundaries, and golden eval datasets."
category: "data-ml"
kind: "reference"
globs: ["**/prompts/**/*.md", "**/prompts/**/*.txt"]
triggers: ["prompt-engineer", "prompt engineering", "prompt template", "few-shot", "prompt eval", "structured output", "prompt injection", "rubric"]
always_apply: false
---

# Systematic Prompt Engineering Standards (`Jeffallan/claude-skills`)

## Invariants
1. **Treat Prompts Like Versioned Code**: Separate stable static instructions (cacheable prefix) from dynamic context and untrusted user/external data wrapped in explicit delimiters (`<untrusted_input>...</untrusted_input>`).
2. **Explicit Output Contracts**: Enforce machine-readable outputs via strict JSON Schema / tool-calling schemas with explicit enums and nullable fields rather than hoping prose instructions keep JSON valid.
3. **Calibrated, Non-Redundant Examples**: Provide 2–4 diverse high-signal examples (including an edge case and a refusal/unknown case) instead of walls of repetitive rules; state concrete failure boundaries and what to return when evidence is missing.
4. **Eval-Driven Iteration**: Never tune prompts purely by vibes — maintain a versioned golden evaluation set (typical inputs, edge cases, adversarial injections) and measure pass rate, schema validity, latency, and token cost before and after every prompt edit.
