#![allow(clippy::all, unused)]

use crate::tools::minikit::stacks::layers;
use crate::tools::minikit::stacks::{Stack, StackFile};

/// Modern Python CLI using uv + Typer + Rich + Pydantic v2 + Ruff + Pyrefly + pytest.
pub fn python_cli() -> Stack {
    let py_tools = layers::python_tool_sections("src", "pyrefly");
    Stack {
        hooks: vec![],
        name: "python-cli".into(),
        runtime: "uv".into(),
        description: "Modern Python CLI with uv, Typer, Rich, Pydantic v2, Ruff, Pyrefly & pytest"
            .into(),
        packages: vec!["typer".into(), "rich".into(), "pydantic".into()],
        dev_packages: vec!["pytest".into(), "ruff".into(), "pyrefly".into()],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "pyproject.toml".into(),
                content: format!(
                    r##"[project]
name = "{{{{project_slug}}}}"
version = "0.1.0"
description = "Python CLI scaffolded with minicode + MiniKit"
requires-python = ">=3.11"
dependencies = [
    "typer{{{{pkg:typer}}}}",
    "rich{{{{pkg:rich}}}}",
    "pydantic{{{{pkg:pydantic:^2}}}}",
]

[project.scripts]
{{{{project_slug}}}} = "{{{{project_ident}}}}.cli:app"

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
                content: "\"\"\"{{project_name}} CLI package.\"\"\"\n".into(),
                binary_content: None,
            },
            StackFile {
                path: "src/{{project_ident}}/cli.py".into(),
                content: r##"import typer
from pydantic import BaseModel
from rich.console import Console

app = typer.Typer(help="{{project_name}} CLI powered by Typer + Rich")
console = Console()


class Greeting(BaseModel):
    recipient: str
    message: str


def build_greeting(name: str) -> Greeting:
    clean = name.strip() or "World"
    return Greeting(recipient=clean, message=f"Hello, {clean}!")


@app.command()
def greet(name: str = typer.Option("World", "--name", "-n", help="Name to greet")) -> None:
    """Print a styled greeting."""
    result = build_greeting(name)
    console.print(f"[bold cyan]{result.message}[/bold cyan]")


if __name__ == "__main__":
    app()
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "tests/test_cli.py".into(),
                content: r##"from typer.testing import CliRunner

from {{project_ident}}.cli import app, build_greeting

runner = CliRunner()


def test_build_greeting() -> None:
    result = build_greeting("MiniKit")
    assert result.message == "Hello, MiniKit!"


def test_cli_greet() -> None:
    res = runner.invoke(app, ["--name", "Developer"])
    assert res.exit_code == 0
    assert "Hello, Developer!" in res.stdout
"##
                .into(),
                binary_content: None,
            },
            layers::standard_justfile(
                "uv run {{project_slug}} --name Developer",
                "uv run ruff check .",
                "uv run ruff format .",
                "uv run pyrefly check",
                "uv run pytest",
                "uv build",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "__pycache__/\n*.py[cod]\n.venv/\ndist/\n.pytest_cache/\n.ruff_cache/\n"
                    .into(),
                binary_content: None,
            },
        ],
    }
}

/// Rust-accelerated Python data & analytics pipeline using Astral's full stack (uv + Ruff + ty) + Polars + DuckDB.
pub fn python_data() -> Stack {
    let py_tools = layers::python_tool_sections("src", "ty");
    Stack {
        hooks: vec![],
        name: "python-data".into(),
        runtime: "uv".into(),
        description:
            "Rust-accelerated Python Data Pipeline with Polars, DuckDB, Pydantic v2, uv, Ruff & Astral ty"
                .into(),
        packages: vec!["polars".into(), "duckdb".into(), "pydantic".into()],
        dev_packages: vec!["pytest".into(), "ruff".into(), "ty".into()],
        transitive_packages: vec![],
        files: vec![
            StackFile {
                path: "pyproject.toml".into(),
                content: format!(
                    r##"[project]
name = "{{{{project_slug}}}}"
version = "0.1.0"
description = "Rust-accelerated Python data pipeline (Polars + DuckDB + Ruff + ty)"
requires-python = ">=3.11"
dependencies = [
    "polars{{{{pkg:polars}}}}",
    "duckdb{{{{pkg:duckdb}}}}",
    "pydantic{{{{pkg:pydantic:^2}}}}",
]

[dependency-groups]
dev = [
    "pytest{{{{pkg:pytest}}}}",
    "ruff{{{{pkg:ruff}}}}",
    "ty{{{{pkg:ty}}}}",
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
                content: "\"\"\"{{project_name}} data pipeline package.\"\"\"\n".into(),
                binary_content: None,
            },
            StackFile {
                path: "src/{{project_ident}}/pipeline.py".into(),
                content: r##"import polars as pl
from pydantic import BaseModel


class MetricSummary(BaseModel):
    category: str
    total: float
    count: int


def summarize_records(df: pl.DataFrame) -> list[MetricSummary]:
    """Aggregate numeric values per category using Polars (Rust)."""
    grouped = (
        df.group_by("category")
        .agg(
            pl.col("value").sum().alias("total"),
            pl.len().alias("count"),
        )
        .sort("category")
    )
    return [
        MetricSummary(
            category=str(row["category"]),
            total=float(row["total"]),
            count=int(row["count"]),
        )
        for row in grouped.iter_rows(named=True)
    ]
"##
                .into(),
                binary_content: None,
            },
            StackFile {
                path: "tests/test_pipeline.py".into(),
                content: r##"import polars as pl

from {{project_ident}}.pipeline import summarize_records


def test_summarize_records() -> None:
    df = pl.DataFrame(
        {
            "category": ["a", "b", "a"],
            "value": [10.0, 5.5, 15.0],
        }
    )
    summary = summarize_records(df)
    assert len(summary) == 2
    assert summary[0].category == "a"
    assert summary[0].total == 25.0
    assert summary[0].count == 2
"##
                .into(),
                binary_content: None,
            },
            layers::standard_justfile(
                "uv run python -c \"import polars as pl; print(pl.__version__)\"",
                "uv run ruff check .",
                "uv run ruff format .",
                "uv run ty check",
                "uv run pytest",
                "uv build",
            ),
            StackFile {
                path: ".gitignore".into(),
                content: "__pycache__/\n*.py[cod]\n.venv/\ndist/\n.pytest_cache/\n.ruff_cache/\n"
                    .into(),
                binary_content: None,
            },
        ],
    }
}
