#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::layers;
use crate::tools::minikit::stacks::{Stack, StackFile};

pub fn express_api() -> Stack {
    let mut files = vec![
        StackFile {
            path: "package.json".into(),
            content: r##"{
  "name": "{{project_slug}}",
  "version": "1.0.0",
  "type": "module",
  "scripts": {
    "dev": "tsx watch src/index.ts",
    "build": "tsc",
    "start": "node dist/index.js",
    "lint": "oxlint",
    "lint:fix": "oxlint --fix",
    "format": "oxfmt",
    "format:check": "oxfmt --check",
    "typecheck": "tsc --noEmit",
    "check": "oxfmt --check && oxlint && tsc --noEmit"
  },
  "dependencies": {
    "express": "{{pkg:express:^5}}",
    "cors": "{{pkg:cors}}",
    "zod": "{{pkg:zod}}",
    "dotenv": "{{pkg:dotenv}}"
  },
  "devDependencies": {
    "typescript": "{{pkg:typescript:^5}}",
    "@types/express": "{{pkg:@types/express:^5}}",
    "@types/cors": "{{pkg:@types/cors}}",
    "@types/node": "{{pkg:@types/node}}",
    "tsx": "{{pkg:tsx}}",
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
    "module": "NodeNext",
    "moduleResolution": "NodeNext",
    "lib": ["ES2022"],
    "outDir": "./dist",
    "rootDir": "./src",
    "strict": true,
    "esModuleInterop": true,
    "skipLibCheck": true,
    "forceConsistentCasingInFileNames": true
  },
  "include": ["src/**/*"]
}
"##
            .into(),
            binary_content: None,
        },
        StackFile {
            path: "src/index.ts".into(),
            content: r##"import cors from 'cors';
import dotenv from 'dotenv';
import express from 'express';

dotenv.config();

const app = express();
const PORT = process.env.PORT || 3000;

app.use(cors());
app.use(express.json());

app.get('/health', (_req, res) => {
  res.json({ status: 'healthy', timestamp: new Date().toISOString() });
});

app.listen(PORT, () => {
  console.log(`Server listening on http://localhost:${PORT}`);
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
        StackFile {
            path: "README.md".into(),
            content: r##"# {{project_name}}

Express 5 + TypeScript + Zod API powered by Oxlint & Oxfmt (Rust).

## Getting Started

```bash
bun install
bun run dev
bun run check
```
"##
            .into(),
            binary_content: None,
        },
    ];
    files.extend(layers::oxc_config_files(&["typescript", "unicorn"]));

    Stack {
        hooks: vec![],
        name: "express-api".into(),
        runtime: "bun".into(),
        description: "Express 5 + TypeScript + Zod API with Oxlint & Oxfmt (Rust)".into(),
        packages: vec![
            "express".into(),
            "cors".into(),
            "zod".into(),
            "dotenv".into(),
        ],
        dev_packages: vec![
            "typescript".into(),
            "@types/express".into(),
            "@types/cors".into(),
            "@types/node".into(),
            "tsx".into(),
            "oxlint".into(),
            "oxfmt".into(),
        ],
        transitive_packages: vec![],
        files,
    }
}
