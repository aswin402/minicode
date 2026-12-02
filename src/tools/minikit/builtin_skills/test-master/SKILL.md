---
name: "test-master"
description: "Comprehensive software testing strategy & quality engineering (Jeffallan/claude-skills test-master): balanced test pyramid, contract & property-based testing, boundary/error-path coverage, deterministic isolation, and mutation-resistant assertions."
category: "testing"
kind: "workflow"
globs: []
triggers: ["test-master", "test strategy", "test pyramid", "property-based test", "contract test", "mutation testing", "test coverage", "improve tests", "write tests"]
allowed_tools: ["read_file", "write_file", "patch_file", "exec_cmd", "power_verify"]
always_apply: false
---

# Comprehensive Test Strategy & Quality Engineering (`Jeffallan/claude-skills`)

## Core Testing Architecture
1. **Right-Sized Test Pyramid**:
   - **Unit Tests (Fast & Pure)**: Pin domain algorithms, edge cases (empty, zero, max, malformed, Unicode, boundary off-by-one), and state transitions with zero network/sleep flakiness.
   - **Integration / Contract Tests**: Exercise real database migrations, serialization schemas, HTTP handlers, and module boundaries against ephemeral temp/container fixtures.
   - **Focused E2E Smoke Paths**: Cover critical end-to-end user journeys without duplicating unit-level permutations in slow browser runners.
2. **Falsifiable, Mutation-Resistant Assertions**: Assert exact observable outputs and state invariants (never mirror production formulas or assert merely that mocks were called); test error paths as thoroughly as happy paths.
3. **Property-Based & Fuzz Verification**: For parsers, serializers, encoders, and math invariants, test round-trip properties (`decode(encode(x)) == x`), idempotence (`f(f(x)) == f(x)`), and panic-freedom over arbitrary inputs.
4. **Zero Shared Mutable Flake**: Isolate temp directories, ports, env vars, and clocks per test; verify the full suite cleanly via `power_verify`.
