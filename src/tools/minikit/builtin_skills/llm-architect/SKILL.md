---
name: "llm-architect"
description: "Production LLM & AI agent systems architecture (Jeffallan/claude-skills llm-architect): model tier routing, prefix/semantic caching, token/latency/cost budgets, deterministic guardrails, tool sandboxing, and eval telemetry."
category: "architecture"
kind: "reference"
globs: []
triggers: ["llm-architect", "llm architecture", "ai engineer", "agent architecture", "model routing", "token budget", "llm gateway", "llm observability", "guardrails"]
always_apply: false
---

# Production LLM & Agent Systems Architecture (`Jeffallan/claude-skills`)

## Invariants
1. **Model Routing & Cost/Latency Budgets**: Route classification/extraction/formatting to fast small models, reserve frontier reasoning models for high-complexity synthesis, and enforce hard per-request token, iteration, and wall-clock budgets with graceful degradation.
2. **Cache-Friendly Prefix Topology**: Keep immutable system instructions and sorted tool schemas at the exact start of prompts to maximize KV prefix cache hit rates; isolate volatile per-turn telemetry at the tail.
3. **Deterministic Guardrails Outside the Model**: Validate tool arguments, file boundaries, SQL/shell safety, PII redaction, and output schemas in deterministic application code — never rely on prompt prose alone for security boundaries.
4. **Full-Trace Observability & Regression Evals**: Log model ID, prompt version hash, latency (TTFT + total), input/cached/output tokens, tool calls, and failure modes; gate prompt/model upgrades on automated offline evaluation suites.
