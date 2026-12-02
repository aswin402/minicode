---
name: "flask"
description: "Production Python Flask engineering (Jeffallan/claude-skills flask-expert): application factory pattern, modular Blueprints, SQLAlchemy 2.0 session boundaries, Pydantic/Marshmallow validation, and WSGI/Gunicorn hardening."
category: "backend"
kind: "reference"
globs: ["**/wsgi.py", "**/blueprints/**/*.py"]
triggers: ["flask", "flask-expert", "flask blueprint", "werkzeug", "jinja2", "gunicorn", "flask sqlalchemy", "create_app"]
always_apply: false
---

# Flask Engineering Standards (`Jeffallan/claude-skills`)

## Invariants
1. **Application Factory & Blueprints**: Always initialize Flask inside `create_app(config_object=...)` and partition routes by domain `Blueprint` — never bind global module-level `app = Flask(__name__)` with circular imports.
2. **Strict Request & Response Contracts**: Validate incoming JSON/query payloads at the route edge via Pydantic v2 or Marshmallow schemas, returning uniform RFC 9457 JSON errors from registered `@app.errorhandler(...)` hooks.
3. **Database & Request Context Safety**: Scope SQLAlchemy 2.0 sessions strictly per request (`teardown_appcontext`), prevent N+1 queries via `selectinload`/`joinedload`, and never leak global mutable state across WSGI worker threads.
4. **Production Security & Deployment**: Enable CSRF protection on cookie-authenticated forms, set `SESSION_COOKIE_HTTPONLY`, `SESSION_COOKIE_SECURE`, and `SESSION_COOKIE_SAMESITE="Lax"`, serve behind Gunicorn/uWSGI (never Flask's dev server), and test via `app.test_client()`.
