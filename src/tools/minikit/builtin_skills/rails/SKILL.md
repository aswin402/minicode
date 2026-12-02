---
name: "rails"
description: "Modern Ruby on Rails 7/8 engineering (Jeffallan/claude-skills rails-expert): Hotwire/Turbo Frames & Streams, ActiveRecord N+1 prevention, strong parameters, reversible migrations, ActiveJob idempotency, and RSpec/Minitest."
category: "backend"
kind: "reference"
globs: ["Gemfile", "config/routes.rb", "*.rb", "*.erb"]
triggers: ["rails", "rails-expert", "ruby on rails", "activerecord", "hotwire", "turbo frames", "sidekiq", "rspec", "gemfile"]
always_apply: false
---

# Ruby on Rails 7/8 Engineering Standards (`Jeffallan/claude-skills`)

## Invariants
1. **Thin Controllers, Focused Domain Objects**: Keep controllers restricted to parameter whitelisting (`params.expect(...)` / strong params), authorization (Pundit/ActionPolicy), invoking a cohesive Model/Service object, and rendering HTML/Turbo/JSON responses.
2. **ActiveRecord Query Hygiene**:
   - Eliminate N+1 queries with `.includes(...)` / `.preload(...)` / `.strict_loading` and move heavy aggregations into SQL scopes rather than instantiating thousands of AR objects in Ruby.
   - Wrap multi-record state transitions in `ActiveRecord::Base.transaction` with database-level unique indexes and foreign-key constraints matching model validations.
3. **Hotwire / Turbo Discipline**: Prefer server-rendered Turbo Frames and Turbo Streams over duplicating full client-side state machines; keep Stimulus controllers tiny, single-purpose, and cleanup-safe (`disconnect()`).
4. **Safe Migrations & Idempotent Jobs**: Write reversible migrations (`change`), add indexes `algorithm: :concurrently` on Postgres, pass primitive IDs (never serialized AR models) to ActiveJob/Sidekiq workers, and verify with RSpec/Minitest + RuboCop.
