#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::layers;
use crate::tools::minikit::stacks::{Stack, StackFile};

/// ElysiaJS Bun-native end-to-end type-safe API with TypeBox validation, Biome v2, bun test & justfile.
pub fn elysia_api() -> Stack {
    Stack {
        hooks: vec![],
        name: "elysia-api".into(),
        runtime: "bun".into(),
        description:
            "ElysiaJS (Bun-native type-safe API) + TypeBox validation + Biome v2 + bun test & justfile"
                .into(),
        packages: vec!["elysia".into()],
        dev_packages: vec![
            "@biomejs/biome".into(),
            "@types/bun".into(),
            "typescript".into(),
        ],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "package.json".into(),
                content: r##"{
  "name": "{{project_slug}}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "bun --watch src/index.ts",
    "start": "bun run src/index.ts",
    "lint": "biome lint .",
    "format": "biome format --write .",
    "typecheck": "tsc --noEmit",
    "test": "bun test"
  },
  "dependencies": {
    "elysia": "{{pkg:elysia:^1}}"
  },
  "devDependencies": {
    "@biomejs/biome": "{{pkg:@biomejs/biome:^2}}",
    "@types/bun": "{{pkg:@types/bun}}",
    "typescript": "{{pkg:typescript:^5}}"
  }
}
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "tsconfig.json".into(),
                content: r##"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true,
    "types": ["bun"]
  },
  "include": ["src", "tests"]
}
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "src/app.ts".into(),
                content: r##"import { Elysia, t } from 'elysia';

export const app = new Elysia()
  .get('/health', () => ({
    status: 'ok',
    service: '{{project_slug}}',
    runtime: 'bun+elysia',
  }))
  .post(
    '/api/echo',
    ({ body }) => ({
      echo: body.message,
      length: body.message.length,
    }),
    {
      body: t.Object({
        message: t.String({ minLength: 1 }),
      }),
    },
  );

export type App = typeof app;
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "src/index.ts".into(),
                content: r##"import { app } from './app';

const port = Number(process.env.PORT ?? 3000);
app.listen(port);
console.log(`{{project_name}} listening on http://localhost:${port}`);
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "tests/app.test.ts".into(),
                content: r##"import { describe, expect, it } from 'bun:test';
import { app } from '../src/app';

describe('Elysia API', () => {
  it('returns healthy status on GET /health', async () => {
    const res = await app.handle(new Request('http://localhost/health'));
    expect(res.status).toBe(200);
    const body = (await res.json()) as { status: string };
    expect(body.status).toBe('ok');
  });

  it('validates and echoes POST /api/echo', async () => {
    const res = await app.handle(
      new Request('http://localhost/api/echo', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ message: 'hello' }),
      }),
    );
    expect(res.status).toBe(200);
    const body = (await res.json()) as { echo: string; length: number };
    expect(body).toEqual({ echo: 'hello', length: 5 });
  });
});
"##
                .into(),
                binary_content: None,
            },
            layers::biome_config_file(),
            layers::standard_justfile(
                "bun run dev",
                "bun run lint",
                "bun run format",
                "bun run typecheck",
                "bun run test",
                "bun run typecheck",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "node_modules/\ndist/\n.env\n".into(),
                binary_content: None,
            },
        ],
    }
}

/// Cloudflare Workers + Hono + TypeScript + Wrangler + Oxlint & Oxfmt + Vitest + justfile.
pub fn cloudflare_worker() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "wrangler dev",
    "deploy": "wrangler deploy",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "typecheck": "tsc --noEmit",
    "test": "vitest run"
  },
  "dependencies": {
    "hono": "{{pkg:hono:^4}}"
  },
  "devDependencies": {
    "@cloudflare/workers-types": "{{pkg:@cloudflare/workers-types:^4}}",
    "oxfmt": "{{pkg:oxfmt}}",
    "oxlint": "{{pkg:oxlint}}",
    "typescript": "{{pkg:typescript:^5}}",
    "vitest": "{{pkg:vitest}}",
    "wrangler": "{{pkg:wrangler:^4}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "wrangler.toml".into(),
            content: r##"name = "{{project_slug}}"
main = "src/index.ts"
compatibility_date = "2025-03-01"

[vars]
APP_NAME = "{{project_name}}"
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "tsconfig.json".into(),
            content: r##"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "lib": ["ES2022"],
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true,
    "types": ["@cloudflare/workers-types"]
  },
  "include": ["src"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/index.ts".into(),
            content: r##"import { Hono } from 'hono';

export interface Bindings {
  APP_NAME?: string;
}

export const app = new Hono<{ Bindings: Bindings }>();

app.get('/health', (c) =>
  c.json({
    status: 'ok',
    service: c.env?.APP_NAME ?? '{{project_slug}}',
    runtime: 'cloudflare-workers',
  }),
);

app.get('/api/hello', (c) => {
  const name = c.req.query('name') ?? 'world';
  return c.json({ message: `Hello, ${name}!` });
});

export default app;
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/index.test.ts".into(),
            content: r##"import { describe, expect, it } from 'vitest';
import { app } from './index';

describe('Cloudflare Worker Hono routes', () => {
  it('responds ok on GET /health', async () => {
    const res = await app.request('/health');
    expect(res.status).toBe(200);
    const body = (await res.json()) as { status: string };
    expect(body.status).toBe('ok');
  });

  it('greets query parameter on GET /api/hello', async () => {
    const res = await app.request('/api/hello?name=edge');
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ message: 'Hello, edge!' });
  });
});
"##
            .into(),
            binary_content: None,
        },
        layers::standard_justfile(
            "bun run dev",
            "bun run lint",
            "bun run format",
            "bun run typecheck",
            "bun run test",
            "bun run deploy",
        ),
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.wrangler/\n.dev.vars\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "cloudflare-worker".into(),
        runtime: "bun".into(),
        description:
            "Cloudflare Workers + Hono + TypeScript + Wrangler + Oxlint, Oxfmt, Vitest & justfile"
                .into(),
        packages: vec!["hono".into()],
        dev_packages: vec![
            "@cloudflare/workers-types".into(),
            "oxfmt".into(),
            "oxlint".into(),
            "typescript".into(),
            "vitest".into(),
            "wrangler".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}

/// Model Context Protocol (MCP) Server in TypeScript with @modelcontextprotocol/sdk, Zod, stdio transport, Vitest & justfile.
pub fn mcp_server_ts() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "bin": {
    "{{project_slug}}": "./dist/index.js"
  },
  "scripts": {
    "dev": "bun run src/index.ts",
    "build": "tsc",
    "typecheck": "tsc --noEmit",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "test": "vitest run"
  },
  "dependencies": {
    "@modelcontextprotocol/sdk": "{{pkg:@modelcontextprotocol/sdk:^1}}",
    "zod": "{{pkg:zod:^4}}"
  },
  "devDependencies": {
    "@types/node": "{{pkg:@types/node}}",
    "oxfmt": "{{pkg:oxfmt}}",
    "oxlint": "{{pkg:oxlint}}",
    "typescript": "{{pkg:typescript:^5}}",
    "vitest": "{{pkg:vitest}}"
  }
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "tsconfig.json".into(),
            content: r##"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "NodeNext",
    "moduleResolution": "NodeNext",
    "outDir": "./dist",
    "rootDir": "./src",
    "strict": true,
    "esModuleInterop": true,
    "skipLibCheck": true,
    "types": ["node"]
  },
  "include": ["src"],
  "exclude": ["src/**/*.test.ts"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/tools.ts".into(),
            content: r##"export function formatGreeting(name: string): string {
  const cleaned = name.trim() || 'world';
  return `Hello from {{project_name}}, ${cleaned}!`;
}

export function sumNumbers(a: number, b: number): number {
  return a + b;
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/index.ts".into(),
            content: r##"#!/usr/bin/env node
import { McpServer } from '@modelcontextprotocol/sdk/server/mcp.js';
import { StdioServerTransport } from '@modelcontextprotocol/sdk/server/stdio.js';
import { z } from 'zod';
import { formatGreeting, sumNumbers } from './tools.js';

const greetInputSchema = {
  name: z.string().describe('Name to greet'),
};

const addInputSchema = {
  a: z.number().describe('First number'),
  b: z.number().describe('Second number'),
};

export function createServer(): McpServer {
  const server = new McpServer({
    name: '{{project_slug}}',
    version: '0.1.0',
  });

  server.registerTool(
    'greet',
    {
      description: 'Return a greeting message for a given name.',
      inputSchema: greetInputSchema,
    },
    async ({ name }: { name: string }) => ({
      content: [{ type: 'text', text: formatGreeting(name) }],
    }),
  );

  server.registerTool(
    'add',
    {
      description: 'Add two numbers together.',
      inputSchema: addInputSchema,
    },
    async ({ a, b }: { a: number; b: number }) => ({
      content: [{ type: 'text', text: String(sumNumbers(a, b)) }],
    }),
  );

  return server;
}

async function main(): Promise<void> {
  const server = createServer();
  const transport = new StdioServerTransport();
  await server.connect(transport);
  // IMPORTANT: Never use console.log() on stdio MCP servers — stdout is reserved for JSON-RPC frames.
  console.error('{{project_slug}} MCP server running on stdio');
}

main().catch((error: unknown) => {
  console.error('MCP server fatal error:', error);
  process.exit(1);
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/tools.test.ts".into(),
            content: r##"import { describe, expect, it } from 'vitest';
import { formatGreeting, sumNumbers } from './tools';

describe('MCP tool handlers', () => {
  it('formats greeting cleanly', () => {
    expect(formatGreeting('MiniCode')).toContain('MiniCode');
  });

  it('adds two numbers accurately', () => {
    expect(sumNumbers(17, 25)).toBe(42);
  });
});
"##
            .into(),
            binary_content: None,
        },
        layers::standard_justfile(
            "bun run dev",
            "bun run lint",
            "bun run format",
            "bun run typecheck",
            "bun run test",
            "bun run build",
        ),
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "mcp-server-ts".into(),
        runtime: "bun".into(),
        description:
            "Model Context Protocol (MCP) Server in TypeScript (stdio + Zod + Oxlint, Oxfmt, Vitest & justfile)"
                .into(),
        packages: vec!["@modelcontextprotocol/sdk".into(), "zod".into()],
        dev_packages: vec![
            "@types/node".into(),
            "oxfmt".into(),
            "oxlint".into(),
            "typescript".into(),
            "vitest".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}

/// Model Context Protocol (MCP) Server in Python with uv, FastMCP, Pydantic v2, Ruff, Pyrefly, pytest & justfile.
pub fn mcp_server_py() -> Stack {
    let py_tools = layers::python_tool_sections("src", "pyrefly");
    Stack {
        hooks: vec![],
        name: "mcp-server-py".into(),
        runtime: "uv".into(),
        description:
            "Model Context Protocol (MCP) Server in Python (uv + FastMCP + Ruff + Pyrefly + pytest & justfile)"
                .into(),
        packages: vec!["fastmcp".into(), "pydantic".into()],
        dev_packages: vec!["pytest".into(), "ruff".into(), "pyrefly".into()],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "pyproject.toml".into(),
                content: format!(
                    r##"[project]
name = "{{{{project_slug}}}}"
version = "0.1.0"
description = "Python MCP server scaffolded with minicode + MiniKit"
requires-python = ">=3.11"
dependencies = [
    "fastmcp{{{{pkg:fastmcp}}}}",
    "pydantic{{{{pkg:pydantic:^2}}}}",
]

[project.scripts]
{{{{project_slug}}}} = "{{{{project_ident}}}}.server:main"

[dependency-groups]
dev = [
    "pytest{{{{pkg:pytest}}}}",
    "ruff{{{{pkg:ruff}}}}",
    "pyrefly{{{{pkg:pyrefly}}}}",
]

[build-system]
requires = ["hatchling"]
build-backend = "hatchling.build"

[tool.hatch.build.targets.wheel]
packages = ["src/{{{{project_ident}}}}"]

{py_tools}"##
                ),
                binary_content: None,
            },
            StackFile {
                path: "src/{{project_ident}}/__init__.py".into(),
                content: "\"\"\"{{project_name}} MCP server package.\"\"\"\n".into(),
                binary_content: None,
            },
            StackFile {
                path: "src/{{project_ident}}/server.py".into(),
                content: r##"from fastmcp import FastMCP

mcp = FastMCP("{{project_slug}}")


def format_greeting(name: str) -> str:
    cleaned = name.strip() or "world"
    return f"Hello from {{project_name}}, {cleaned}!"


def sum_numbers(a: float, b: float) -> float:
    return a + b


@mcp.tool()
def greet(name: str) -> str:
    """Return a greeting message for a given name."""
    return format_greeting(name)


@mcp.tool()
def add(a: float, b: float) -> float:
    """Add two numbers together."""
    return sum_numbers(a, b)


def main() -> None:
    mcp.run(transport="stdio")


if __name__ == "__main__":
    main()
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "tests/test_server.py".into(),
                content: r##"from {{project_ident}}.server import format_greeting, sum_numbers


def test_greet() -> None:
    assert "MiniCode" in format_greeting("MiniCode")


def test_add() -> None:
    assert sum_numbers(19, 23) == 42
"##
                .into(),
                binary_content: None,
            },
            layers::standard_justfile(
                "uv run {{project_slug}}",
                "uv run ruff check .",
                "uv run ruff format .",
                "uv run pyrefly check",
                "uv run pytest",
                "uv sync --frozen",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "__pycache__/\n*.py[cod]\n.venv/\n.env\n.pytest_cache/\n.ruff_cache/\n"
                    .into(),
                binary_content: None,
            },
        ],
    }
}
