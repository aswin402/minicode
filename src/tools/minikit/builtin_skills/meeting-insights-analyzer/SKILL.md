---
name: "meeting-insights-analyzer"
description: "Distill engineering and product meeting transcripts into grounded Decisions, Action Items (owner + due date), Open Risks, communication patterns, and crisp follow-up briefs (ComposioHQ/awesome-claude-skills)."
category: "docs"
kind: "workflow"
globs: ["**/meetings/**/*.md", "**/transcripts/**/*"]
triggers: ["meeting-insights-analyzer", "meeting transcript", "meeting notes", "action items", "meeting summary", "analyze meeting", "transcript insights"]
allowed_tools: ["read_file", "write_file", "patch_file", "record_decision"]
always_apply: false
---

# Meeting Transcript & Insights Analyzer (`ComposioHQ/awesome-claude-skills`)

## Structured Distillation Protocol
1. **Separate Facts From Ambiguity**: Ground every extracted item directly in quoted or timestamped speaker statements — never invent owners, deadlines, or consensus that were not actually stated in the transcript.
2. **Emit 4 Scannable Output Sections**:
   - **Decisions Made**: Crisp list of settled choices with rationale (record repository-level architectural decisions via `record_decision` when relevant).
   - **Action Items Table**: `| Owner | Concrete Action | Due / Milestone | Status |` — flag `[OWNER NEEDED]` explicitly if unassigned.
   - **Open Questions & Risks**: Unresolved blockers, conflicting assumptions, and deferred trade-offs requiring follow-up.
   - **Communication & Alignment Signals** (when asked for coaching/retrospective analysis): Recurring bottlenecks, unanswered questions, talk-time balance, and concrete facilitation improvements.
3. **Keep Follow-Ups Tight**: Write a ready-to-share <= 12-line executive summary at the top so teammates can scan outcomes in under 30 seconds.
