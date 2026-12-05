#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::layers;
use crate::tools::minikit::stacks::{Stack, StackFile};

pub fn hono_api() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "1.0.0",
  "type": "module",
  "scripts": {
    "dev": "bun --watch src/server.ts",
    "start": "bun run src/server.ts",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "typecheck": "tsc --noEmit",
    "check": "oxfmt --check && oxlint && tsc --noEmit"
  },
  "dependencies": {
    "hono": "{{pkg:hono:^4}}",
    "pino": "{{pkg:pino}}"
  },
  "devDependencies": {
    "typescript": "{{pkg:typescript:^5}}",
    "@types/node": "{{pkg:@types/node}}",
    "pino-pretty": "{{pkg:pino-pretty}}",
    "oxlint": "{{pkg:oxlint}}",
    "oxfmt": "{{pkg:oxfmt}}"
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
    "esModuleInterop": true,
    "skipLibCheck": true,
    "types": ["node"]
  },
  "include": ["src"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/server.ts".into(),
            content: r##"import { Hono } from 'hono';
import { logger as httpLogger } from 'hono/logger';
import { logger } from './utils/logger';

const app = new Hono();
const PORT = process.env.PORT || 3000;

app.use('*', httpLogger());
app.get('/', (c) => {
  logger.info({ port: PORT }, 'Root request');
  return c.text(`running on ${PORT}`);
});
app.get('/health', (c) => c.json({ status: 'ok' }));

export default {
  port: PORT,
  fetch: app.fetch,
};
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/utils/logger.ts".into(),
            content: r##"import pino from 'pino';

const isProd = process.env.NODE_ENV === 'production';

export const logger = pino({
  level: isProd ? 'info' : 'debug',
  transport: !isProd
    ? {
        target: 'pino-pretty',
        options: {
          colorize: true,
          translateTime: 'SYS:standard',
          ignore: 'pid,hostname',
        },
      }
    : undefined,
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "hono-api".into(),
        runtime: "bun".into(),
        description: "Hono API with Bun, Pino logger, Oxlint & Oxfmt (Rust)".into(),
        packages: vec!["hono".into(), "pino".into()],
        dev_packages: vec![
            "typescript".into(),
            "@types/node".into(),
            "pino-pretty".into(),
            "oxlint".into(),
            "oxfmt".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}

pub fn hono_full() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "1.0.0",
  "type": "module",
  "scripts": {
    "dev": "bun --watch src/server.ts",
    "start": "bun run src/server.ts",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "typecheck": "tsc --noEmit",
    "prisma:generate": "prisma generate"
  },
  "dependencies": {
    "hono": "{{pkg:hono:^4}}",
    "better-auth": "{{pkg:better-auth}}",
    "@prisma/client": "{{pkg:@prisma/client:^6}}",
    "zod": "{{pkg:zod}}",
    "pino": "{{pkg:pino}}",
    "@prisma/adapter-pg": "{{pkg:@prisma/adapter-pg:^6}}",
    "dotenv": "{{pkg:dotenv}}",
    "pg": "{{pkg:pg}}"
  },
  "devDependencies": {
    "typescript": "{{pkg:typescript:^5}}",
    "@types/node": "{{pkg:@types/node}}",
    "prisma": "{{pkg:prisma:^6}}",
    "pino-pretty": "{{pkg:pino-pretty}}",
    "@types/pg": "{{pkg:@types/pg}}",
    "oxlint": "{{pkg:oxlint}}",
    "oxfmt": "{{pkg:oxfmt}}"
  }
}
"##.into(),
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
    "esModuleInterop": true,
    "skipLibCheck": true,
    "types": ["node"]
  },
  "include": ["src"]
}
"##.into(),
                binary_content: None,
            },
            StackFile {
                path: "src/server.ts".into(),
                content: r##"import { Hono } from "hono";
import { logger as httpLogger } from "hono/logger";
import { cors } from "hono/cors";
import { logger } from "./utils/logger";
import { globalErrorHandler } from "./middleware/error";

const app = new Hono();
const PORT = process.env.PORT || 3000;

app.use("*", httpLogger());
app.use("*", cors({ origin: "*", credentials: true }));

app.get("/", (c) => {
  logger.info("Root route hit");
  return c.text(`running on ${PORT}`);
});

app.get("/health", (c) => {
  return c.json({
    status: "ok",
    uptime: process.uptime(),
    timestamp: new Date().toISOString(),
  });
});

app.notFound((c) => c.json({ message: "Route not found" }, 404));
app.onError(globalErrorHandler);

logger.info(`Server initialized on port ${PORT}`);

export default {
  port: PORT,
  fetch: app.fetch,
};
"##.into(),
                binary_content: None,
            },
            StackFile {
                path: "src/utils/logger.ts".into(),
                content: r##"import pino from "pino";

const isProd = process.env.NODE_ENV === "production";

export const logger = pino({
  level: isProd ? "info" : "debug",
  transport: !isProd ? {
    target: "pino-pretty",
    options: {
      colorize: true,
      translateTime: "SYS:standard",
      ignore: "pid,hostname",
    },
  } : undefined,
});
"##.into(),
                binary_content: None,
            },
            StackFile {
                path: "src/middleware/error.ts".into(),
                content: r##"import type { Context } from "hono";
import { ZodError } from "zod";
import { logger } from "../utils/logger";

export const globalErrorHandler = (err: unknown, c: Context) => {
  if (err instanceof ZodError) {
    logger.warn({ err }, "Validation error");
    return c.json({ message: "Validation failed", issues: err.issues }, 400);
  }
  if (err instanceof Error) {
    logger.error({ err }, err.message);
    return c.json({ message: err.message }, 500);
  }
  logger.fatal({ err }, "Unknown error");
  return c.json({ message: "Internal Server Error" }, 500);
};
"##.into(),
                binary_content: None,
            },
            StackFile {
                path: "src/schema/user.schema.ts".into(),
                content: r##"import { z } from "zod";

export const registerSchema = z.object({
  name: z.string().min(2, "Name too short"),
  email: z.string().email("Invalid email"),
  password: z.string().min(6, "Password must be at least 6 chars"),
});

export const loginSchema = z.object({
  email: z.string().email(),
  password: z.string().min(6),
});
"##.into(),
                binary_content: None,
            },
            StackFile {
                path: "prisma/schema.prisma".into(),
                content: r##"generator client {
  provider = "prisma-client-js"
}

datasource db {
  provider = "postgresql"
  url      = env("DATABASE_URL")
}

model User {
  id        String   @id @default(cuid())
  email     String   @unique
  name      String?
  password  String
  createdAt DateTime @default(now())
  updatedAt DateTime @updatedAt
}
"##.into(),
                binary_content: None,
            },
            StackFile {
                path: "src/utils/prisma.ts".into(),
                content: r##"import "dotenv/config";
import { PrismaPg } from "@prisma/adapter-pg";
import { PrismaClient } from "@prisma/client";
import { Pool } from "pg";

const connectionString = process.env.DATABASE_URL ?? "";
const pool = new Pool({ connectionString });
const adapter = new PrismaPg(pool);
const prisma = new PrismaClient({ adapter });

export { prisma };
"##.into(),
                binary_content: None,
            },
            StackFile {
                path: ".env.example".into(),
                content: "DATABASE_URL=\"postgresql://postgres:CHANGE_ME@localhost:5432/{{project_ident}}\"\nPORT=3000\n".into(),
                binary_content: None,
            },
            StackFile {
                path: ".env".into(),
                content: "DATABASE_URL=\"postgresql://postgres:{{db_password}}@localhost:5432/{{project_ident}}\"\nPORT=3000\n".into(),
                binary_content: None,
            },
        ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "hono-full".into(),
        runtime: "bun".into(),
        description: "Hono + Prisma + Zod + Pino + Better Auth + Oxlint & Oxfmt".into(),
        packages: vec![
            "hono".into(),
            "better-auth".into(),
            "@prisma/client".into(),
            "zod".into(),
            "pino".into(),
            "@prisma/adapter-pg".into(),
            "dotenv".into(),
            "pg".into(),
        ],
        dev_packages: vec![
            "typescript".into(),
            "@types/node".into(),
            "pino-pretty".into(),
            "prisma".into(),
            "@types/pg".into(),
            "oxlint".into(),
            "oxfmt".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}

/// Hono + Drizzle ORM + Postgres + Zod + Oxlint & Oxfmt (zero-codegen lightweight SQL alternative to Prisma).
pub fn hono_drizzle() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "1.0.0",
  "type": "module",
  "scripts": {
    "dev": "bun --watch src/index.ts",
    "start": "bun run src/index.ts",
    "db:generate": "drizzle-kit generate",
    "db:push": "drizzle-kit push",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "typecheck": "tsc --noEmit",
    "check": "oxfmt --check && oxlint && tsc --noEmit"
  },
  "dependencies": {
    "hono": "{{pkg:hono:^4}}",
    "drizzle-orm": "{{pkg:drizzle-orm}}",
    "postgres": "{{pkg:postgres}}",
    "zod": "{{pkg:zod}}",
    "dotenv": "{{pkg:dotenv}}"
  },
  "devDependencies": {
    "drizzle-kit": "{{pkg:drizzle-kit}}",
    "typescript": "{{pkg:typescript:^5}}",
    "@types/node": "{{pkg:@types/node}}",
    "oxlint": "{{pkg:oxlint}}",
    "oxfmt": "{{pkg:oxfmt}}"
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
    "esModuleInterop": true,
    "skipLibCheck": true,
    "types": ["node"]
  },
  "include": ["src", "drizzle.config.ts"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "drizzle.config.ts".into(),
            content: r##"import 'dotenv/config';
import { defineConfig } from 'drizzle-kit';

export default defineConfig({
  schema: './src/db/schema.ts',
  out: './drizzle',
  dialect: 'postgresql',
  dbCredentials: {
    url: process.env.DATABASE_URL ?? '',
  },
});
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/db/schema.ts".into(),
            content: r##"import { pgTable, serial, text, timestamp } from 'drizzle-orm/pg-core';

export const items = pgTable('items', {
  id: serial('id').primaryKey(),
  title: text('title').notNull(),
  createdAt: timestamp('created_at').defaultNow().notNull(),
});

export type Item = typeof items.$inferSelect;
export type NewItem = typeof items.$inferInsert;
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/db/index.ts".into(),
            content: r##"import { drizzle } from 'drizzle-orm/postgres-js';
import postgres from 'postgres';
import * as schema from './schema';

const connectionString =
  process.env.DATABASE_URL ?? 'postgresql://postgres:postgres@localhost:5432/{{project_ident}}';

const client = postgres(connectionString, { prepare: false });
export const db = drizzle(client, { schema });
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/index.ts".into(),
            content: r##"import 'dotenv/config';
import { Hono } from 'hono';
import { logger } from 'hono/logger';
import { z } from 'zod';

const app = new Hono();
const PORT = Number(process.env.PORT ?? 3000);

const createItemSchema = z.object({
  title: z.string().min(1).max(200),
});

app.use('*', logger());

app.get('/health', (c) => c.json({ status: 'ok', service: '{{project_slug}}' }));

app.post('/api/items/validate', async (c) => {
  const body = await c.req.json();
  const parsed = createItemSchema.safeParse(body);
  if (!parsed.success) {
    return c.json({ error: parsed.error.issues }, 400);
  }
  return c.json({ valid: true, item: parsed.data });
});

export default {
  port: PORT,
  fetch: app.fetch,
};
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "docker-compose.yml".into(),
            content: r##"services:
  postgres:
    image: postgres:16-alpine
    restart: unless-stopped
    environment:
      POSTGRES_USER: postgres
      POSTGRES_PASSWORD: '{{db_password}}'
      POSTGRES_DB: '{{project_ident}}'
    ports:
      - '5432:5432'
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: ".env".into(),
            content: "DATABASE_URL=\"postgresql://postgres:{{db_password}}@localhost:5432/{{project_ident}}\"\nPORT=3000\n".into(),
            binary_content: None,
        },
        StackFile {
            path: ".env.example".into(),
            content: "DATABASE_URL=\"postgresql://postgres:CHANGE_ME@localhost:5432/{{project_ident}}\"\nPORT=3000\n".into(),
            binary_content: None,
        },
        StackFile {
            path: ".gitignore".into(),
            content: "node_modules/\ndist/\n.env\n".into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "hono-drizzle".into(),
        runtime: "bun".into(),
        description: "Hono + Drizzle ORM + PostgreSQL + Zod + Oxlint & Oxfmt (Rust)".into(),
        packages: vec![
            "hono".into(),
            "drizzle-orm".into(),
            "postgres".into(),
            "zod".into(),
            "dotenv".into(),
        ],
        dev_packages: vec![
            "drizzle-kit".into(),
            "typescript".into(),
            "@types/node".into(),
            "oxlint".into(),
            "oxfmt".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}
