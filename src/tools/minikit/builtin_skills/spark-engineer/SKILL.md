---
name: "spark-engineer"
description: "Apache Spark & PySpark distributed data engineering (Jeffallan/claude-skills spark-engineer): Catalyst/Tungsten DataFrame expressions, avoiding Python UDFs, shuffle & skew mitigation, broadcast joins, and Delta/Iceberg partitioning."
category: "data-ml"
kind: "reference"
globs: ["*spark*.py", "*spark*.scala"]
triggers: ["spark-engineer", "pyspark", "apache spark", "spark sql", "spark dataframe", "broadcast join", "data skew", "delta lake", "iceberg"]
always_apply: false
---

# Apache Spark & PySpark Engineering Standards (`Jeffallan/claude-skills`)

## Invariants
1. **Stay Inside Catalyst & Tungsten**: Express transformations with built-in `pyspark.sql.functions` / Spark SQL rather than row-by-row Python UDFs (which force JVM-to-Python serialization overhead); if custom Python vectorization is unavoidable, use `@pandas_udf` over Apache Arrow.
2. **Minimize Shuffles & Skew**:
   - Filter and project columns (`select`, `where`) as early as possible for Parquet/Delta predicate and column pushdown.
   - Use `broadcast(small_df)` for small dimension joins, enable Adaptive Query Execution (`spark.sql.adaptive.enabled=true`), and salt skewed join keys instead of letting a single straggler task stall an entire stage.
3. **Partition & Storage Hygiene**: Avoid `.collect()` on unbounded DataFrames, never `repartition(1)` on large datasets, target `128MB–256MB` output Parquet/Delta/Iceberg file sizes, and explicitly pass schemas on ingestion instead of `inferSchema=True` in production.
4. **Verify Execution Plans**: Inspect `df.explain("formatted")` for unintended `Exchange` shuffles, `SortMergeJoin` fallbacks, and full-table scans before running large cluster jobs.
