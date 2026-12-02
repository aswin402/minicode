---
name: "markdown-to-epub"
description: "Convert technical Markdown manuscripts, documentation folders, or essays into clean, standards-compliant EPUB3 ebooks using Pandoc with semantic chapters, custom CSS, cover/metadata, and validation (ComposioHQ/awesome-claude-skills)."
category: "docs"
kind: "workflow"
globs: ["*.epub", "*book*.yaml", "**/manuscript/**/*.md"]
triggers: ["markdown-to-epub", "epub", "convert markdown to epub", "ebook", "pandoc epub", "build epub", "book export"]
allowed_tools: ["read_file", "write_file", "patch_file", "exec_cmd"]
always_apply: false
---

# Markdown to EPUB3 Ebook Pipeline (`ComposioHQ/awesome-claude-skills`)

## Clean Publishing Workflow
1. **Normalize Manuscript & Metadata**:
   - Define structured YAML frontmatter (`title`, `subtitle`, `author`, `lang`, `rights`, `cover-image`) and verify clean `# Chapter` (`H1`) → `## Section` (`H2`) heading hierarchy across ordered source files.
   - Confirm every local image/SVG path resolves cleanly relative to `--resource-path` and includes descriptive `alt` text.
2. **Build Standards-Compliant EPUB3**:
   - Run Pandoc targeting `epub3` with table of contents and clean reader CSS:
     `pandoc metadata.yaml ch01.md ch02.md -o book.epub --to=epub3 --toc --toc-depth=2 --css=epub.css --split-level=1`
   - Keep `epub.css` e-reader resilient: avoid fixed pixel heights, avoid forced dark backgrounds that break e-ink/Kindle night mode, wrap code blocks with `white-space: pre-wrap; overflow-wrap: anywhere;`, and use relative `em`/`rem` sizing.
3. **Validate Output**: Verify the generated archive builds cleanly with zero missing resources (run `epubcheck book.epub` when installed) and inspect chapter splitting & TOC structure before delivering.
