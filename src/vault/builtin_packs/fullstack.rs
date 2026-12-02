//! Native built-in polyglot & full-stack specialist skill pack inspired by `Jeffallan/claude-skills`.
//!
//! Each specialist skill uses canonical technology slugs so MiniVault's set-theoretic stack
//! matcher (`S_id(d) <= T_pkg`), glob specificity, and BM25F auto-activate only the exact
//! manuals relevant to the active repository or prompt — zero static bloat on unrelated stacks.

use crate::vault::builtin::BuiltinSkillDef;

pub const FULLSTACK_PACK_SKILLS: &[BuiltinSkillDef] = &[
    // =========================================================================
    // 1. Languages & Data Specialists
    // =========================================================================
    BuiltinSkillDef {
        name: "typescript",
        content: r#"---
name: "typescript"
description: "Strict TypeScript 5+ engineering: discriminated unions, satisfies, branded types, type predicates, generics, and zero-any module boundaries (Jeffallan/claude-skills)."
category: "language"
kind: "reference"
globs: ["*.ts", "*.tsx", "tsconfig.json"]
triggers: ["typescript", "tsconfig", "discriminated union", "type guard", "branded type", "generics", "satisfies", "type-safe"]
always_apply: false
---

# TypeScript Pro Standards

## Invariants
1. **Strict Compiler Hygiene**: Maintain `strict: true`, `noUncheckedIndexedAccess`, and zero implicit `any`. Prefer `unknown` at untrusted I/O boundaries and narrow with runtime schema validators (`zod`/`valibot`) or explicit type predicates (`val is T`).
2. **Algebraic Modeling**: Model mutually exclusive states with discriminated unions (`{ kind: "loading" } | { kind: "ok"; data: T } | { kind: "error"; error: E }`) and verify exhaustive handling with `const _exhaustive: never = state;`.
3. **Precision Types**:
   - Use `satisfies` to validate object literals against a type without widening literal inference.
   - Use `as const` arrays/maps for declarative lookup tables instead of sprawling `if/else` chains.
   - Use branded types (`type UserId = string & { readonly __brand: "UserId" }`) when distinct IDs could be accidentally swapped.
4. **Module Boundaries**: Export explicit return types on public API functions, prefer `import type` for type-only imports (`verbatimModuleSyntax`), and never silence compiler errors with `@ts-ignore` or `as any`.
"#,
    },
    BuiltinSkillDef {
        name: "python",
        content: r#"---
name: "python"
description: "Modern Python 3.11+ engineering: static typing (Protocol/TypedDict), asyncio TaskGroup, pathlib, ruff/mypy hygiene, and clean packaging (Jeffallan/claude-skills)."
category: "language"
kind: "reference"
globs: ["*.py", "pyproject.toml", "requirements.txt"]
triggers: ["python", "pyproject", "asyncio", "pydantic", "pytest", "ruff", "mypy", "typing", "uv"]
always_apply: false
---

# Python Pro Standards

## Invariants
1. **Modern Type Annotations**: Annotate function signatures with PEP 604 unions (`str | None`), `collections.abc` protocols (`Sequence`, `Mapping`, `Iterable`), `Protocol` for structural duck-typing, and `dataclasses(slots=True, frozen=True)` for immutable value objects.
2. **Structured Concurrency**: Use `asyncio.TaskGroup` and `asyncio.timeout(...)` for bounded async lifecycles; never fire-and-forget `asyncio.create_task()` without keeping a reference and error handler. Offload CPU-bound or blocking I/O via `asyncio.to_thread`.
3. **Correctness Traps**:
   - Never use mutable default arguments (`def f(items=[]):`); default to `None` and allocate inside.
   - Use `pathlib.Path` over string path concatenation and context managers (`with`) for all resources.
   - Catch specific exception classes (`except ValueError as err:`), preserving cause with `raise DomainError(...) from err`.
4. **Tooling & Verification**: Prefer `uv` / `ruff check` / `mypy` / `pytest` with parametrized fixtures for fast deterministic verification.
"#,
    },
    BuiltinSkillDef {
        name: "golang",
        content: r#"---
name: "golang"
description: "Idiomatic Go engineering: small interfaces, context.Context propagation, errgroup concurrency, wrapped sentinel errors, and race-free testing (Jeffallan/claude-skills)."
category: "language"
kind: "reference"
globs: ["*.go", "go.mod"]
triggers: ["golang", "go.mod", "goroutine", "errgroup", "go test", "channels", "context.Context", "go vet"]
always_apply: false
---

# Go Pro Standards

## Invariants
1. **Interface Discipline**: Accept small consumer-defined interfaces and return concrete structs. Keep interfaces 1–3 methods wide and avoid premature interface abstractions.
2. **Context & Cancellation**: Pass `ctx context.Context` as the first parameter of every I/O or long-running function, propagate it downstream, and never store a `Context` inside a struct.
3. **Structured Goroutines**: Every spawned goroutine must have an explicit exit condition and ownership (prefer `errgroup.WithContext` and bounded semaphore channels over unbounded `go func()`). Always verify with `go test -race ./...`.
4. **Explicit Error Wrapping**: Wrap errors with domain context via `fmt.Errorf("load user %s: %w", id, err)` and inspect upstream failures using `errors.Is` / `errors.As` — never ignore returned errors (`_ = ...`) without justification.
5. **Zero-Value Utility**: Design structs so their zero value is safe and ready to use; preallocate slices (`make([]T, 0, n)`) when length is known.
"#,
    },
    BuiltinSkillDef {
        name: "sql",
        content: r#"---
name: "sql"
description: "SQL query engineering & database optimization: CTEs, window functions, composite index ordering, EXPLAIN ANALYZE plans, keyset pagination, and N+1 elimination (Jeffallan/claude-skills)."
category: "database"
kind: "reference"
globs: ["*.sql", "**/migrations/**/*.sql"]
triggers: ["sql", "query optimization", "explain analyze", "window function", "cte", "composite index", "keyset pagination", "n+1 query", "database optimizer"]
always_apply: false
---

# SQL Pro & Database Optimization Standards

## Invariants
1. **Parameterized Queries Only**: Never interpolate user input into SQL strings; always bind parameters (`$1`, `?`, `:name`) to guarantee plan caching and eliminate SQL injection.
2. **Composite Index Ordering (ESR Rule)**: Order multi-column B-Tree indexes by **Equality** columns first, then **Sort** (`ORDER BY`), then **Range** predicates (`>`, `<`, `BETWEEN`). Avoid leading wildcard `LIKE '%term'` on B-Tree indexes (use trigram/GIN or full-text `tsvector`).
3. **Set-Based SQL Over Loops**: Replace application-side N+1 loops with batched `JOIN`s, `IN (SELECT ...)` / `ANY($1)`, CTEs, and window functions (`ROW_NUMBER()`, `LAG()`, `SUM() OVER (...)`).
4. **Keyset Pagination**: Prefer cursor/keyset pagination (`WHERE (created_at, id) < ($1, $2) ORDER BY created_at DESC, id DESC LIMIT $3`) over deep `OFFSET` scans on large tables.
5. **Verify With Plans**: Inspect `EXPLAIN (ANALYZE, BUFFERS)` for sequential scans on large tables, nested-loop blowups, and high shared-buffer reads before shipping heavy queries.
6. **Safe Migrations**: Add nullable columns or defaults cleanly, build indexes `CONCURRENTLY` on live production tables, and separate expand/backfill/contract steps.
"#,
    },
    BuiltinSkillDef {
        name: "cpp",
        content: r#"---
name: "cpp"
description: "Modern C++20/23 systems engineering: RAII, smart pointers, std::span/string_view, constexpr, move semantics, and sanitizer-verified safety (Jeffallan/claude-skills)."
category: "language"
kind: "reference"
globs: ["*.cpp", "*.cc", "*.cxx", "*.hpp", "CMakeLists.txt"]
triggers: ["c++", "cpp", "cmake", "raii", "unique_ptr", "std::span", "asan", "ubsan", "modern cpp"]
always_apply: false
---

# Modern C++20/23 Standards

## Invariants
1. **Strict RAII & Ownership**: Never manage owning memory with raw `new`/`delete`. Express exclusive ownership with `std::unique_ptr`, shared ownership sparingly with `std::shared_ptr`, and non-owning views with references, `std::span<const T>`, or `std::string_view`.
2. **Rule of Zero**: Prefer types composed of RAII members that require no custom destructor, copy, or move constructors; when writing a resource handle, explicitly define or `= delete` all five special members.
3. **Constexpr & Type Safety**: Prefer `enum class`, `std::optional`, `std::variant`, `std::expected`, and `constexpr` tables over C macros, raw unions, and magic sentinel integers.
4. **Build & Sanitizers**: Compile with `-Wall -Wextra -Wpedantic` and test under AddressSanitizer + UndefinedBehaviorSanitizer (`-fsanitize=address,undefined`) to catch lifetime and UB defects deterministically.
"#,
    },
    BuiltinSkillDef {
        name: "java-spring",
        content: r#"---
name: "java-spring"
description: "Modern Java 21+ & Spring Boot architecture: records, sealed hierarchies, constructor DI, @RestControllerAdvice ProblemDetail, transactional boundaries, and Testcontainers (Jeffallan/claude-skills)."
category: "backend"
kind: "reference"
globs: ["*.java", "pom.xml", "build.gradle"]
triggers: ["java", "spring boot", "springboot", "maven", "gradle", "jpa", "hibernate", "testcontainers", "virtual threads"]
always_apply: false
---

# Java 21+ & Spring Boot Standards

## Invariants
1. **Constructor Injection Only**: Inject immutable `private final` dependencies via constructors (never field `@Autowired`), enabling trivial unit testing without reflection.
2. **Modern Java Modeling**: Use `record` for immutable DTOs/commands, `sealed interface` + pattern-matching `switch` for domain outcomes, and `Optional` exclusively as return types (never fields or method parameters).
3. **Clean Persistence & Transactions**:
   - Keep `@Transactional` at the service boundary (read-only queries marked `@Transactional(readOnly = true)`).
   - Prevent JPA N+1 fetches with `@EntityGraph` or `JOIN FETCH` and never expose managed `@Entity` objects directly from controllers (map to DTO records).
4. **Standardized Errors**: Handle domain exceptions centrally in `@RestControllerAdvice` returning RFC 9457 `ProblemDetail` responses with bean validation (`@Valid`).
5. **Realistic Tests**: Use MockMvc/WebTestClient for controller slices and Testcontainers for repository/migration integration tests.
"#,
    },
    BuiltinSkillDef {
        name: "kotlin",
        content: r#"---
name: "kotlin"
description: "Idiomatic Kotlin engineering: structured coroutines, Flow/StateFlow, sealed classes, null-safety, Ktor/Spring/Android Compose state hoisting (Jeffallan/claude-skills)."
category: "language"
kind: "reference"
globs: ["*.kt", "*.kts", "build.gradle.kts"]
triggers: ["kotlin", "coroutines", "stateflow", "jetpack compose", "ktor", "gradle kts", "suspend fun"]
always_apply: false
---

# Kotlin Specialist Standards

## Invariants
1. **Null-Safety Without `!!`**: Eliminate non-null assertions (`!!`); use safe calls (`?.`), Elvis defaults (`?:`), `requireNotNull(...)` at boundaries, and sealed result hierarchies.
2. **Structured Concurrency**: Launch coroutines strictly within scoped lifecycles (`coroutineScope`, `viewModelScope`, `lifecycleScope`) — never `GlobalScope`. Inject `CoroutineDispatcher`s for deterministic testing with `runTest`.
3. **Immutable State & Flow**: Expose read-only `StateFlow<UiState>` / `SharedFlow<Event>` from ViewModels/services while keeping `MutableStateFlow` private. Update state atomically via `_state.update { ... }`.
4. **Compose Hygiene**: Hoist state above stateless `@Composable` components, pass immutable data classes, and avoid side effects directly inside composition bodies (`LaunchedEffect` / `DisposableEffect`).
"#,
    },
    BuiltinSkillDef {
        name: "swift",
        content: r#"---
name: "swift"
description: "Modern Swift 6 & SwiftUI engineering: strict concurrency (Sendable, actor, async/await), value semantics, @Observable state, and retain-cycle prevention (Jeffallan/claude-skills)."
category: "language"
kind: "reference"
globs: ["*.swift", "Package.swift"]
triggers: ["swift", "swiftui", "ios", "macos", "sendable", "swift concurrency", "actor", "observable", "package.swift"]
always_apply: false
---

# Swift & SwiftUI Standards

## Invariants
1. **Value Semantics First**: Model domain data as `struct` and `enum` with associated values; reach for `class` or `actor` only when reference identity or isolated mutable state is required.
2. **Swift Concurrency Safety**: Mark UI-bound models `@MainActor`, protect shared mutable state with `actor`, conform cross-isolation payloads to `Sendable`, and prefer structured `async let` / `TaskGroup` over detached tasks.
3. **SwiftUI Data Flow**: Prefer `@Observable` models and explicit `@State` / `@Binding` ownership; keep `body` pure and fast by extracting small subviews and running async work in `.task(id:)` (auto-cancelling on disappear).
4. **Memory & Error Safety**: Avoid force-unwraps (`!`) outside guaranteed static invariants; capture `[weak self]` in escaping closures to prevent retain cycles.
"#,
    },
    BuiltinSkillDef {
        name: "dotnet",
        content: r#"---
name: "dotnet"
description: "Modern C# & .NET 8/9 backend engineering: Minimal APIs, CancellationToken threading, EF Core AsNoTracking, nullable reference types, and ProblemDetails (Jeffallan/claude-skills)."
category: "backend"
kind: "reference"
globs: ["*.cs", "*.csproj", "*.sln"]
triggers: ["c#", "csharp", "dotnet", ".net", "aspnet", "ef core", "linq", "csproj"]
always_apply: false
---

# C# & .NET Core Standards

## Invariants
1. **Async & Cancellation**: Suffix async methods with `Async`, propagate `CancellationToken ct = default` end-to-end, and NEVER block async paths with `.Result` or `.Wait()` (deadlock and thread-pool starvation risk).
2. **Nullable & Record Modeling**: Enable `<Nullable>enable</Nullable>`, use `sealed record` DTOs and primary constructors for clean DI services, and avoid `async void` outside top-level event handlers.
3. **EF Core Performance**: Apply `.AsNoTracking()` on read-only queries, project directly with `.Select(...)` into DTOs, avoid client-side evaluation traps, and use explicit migrations.
4. **HTTP & DI Hygiene**: Register services with accurate lifetimes (never capture a `Scoped` service inside a `Singleton`), validate options on startup (`ValidateOnStart()`), and return typed `Results.*` / RFC 9457 `ProblemDetails`.
"#,
    },
    BuiltinSkillDef {
        name: "php-laravel",
        content: r#"---
name: "php-laravel"
description: "Modern PHP 8.3+ & Laravel engineering: strict_types, typed DTOs/enums, Eloquent eager loading, FormRequest validation, Policies, and queued jobs (Jeffallan/claude-skills)."
category: "backend"
kind: "reference"
globs: ["*.php", "composer.json", "artisan"]
triggers: ["php", "laravel", "eloquent", "composer", "blade", "livewire", "artisan", "phpstan"]
always_apply: false
---

# Modern PHP 8.3+ & Laravel Standards

## Invariants
1. **Strict Modern PHP**: Begin PHP files with `declare(strict_types=1);`, use constructor property promotion, `readonly` DTO classes, backed `enum`s, and explicit parameter/return types verified by PHPStan/Psalm.
2. **Thin Controllers, Rich Boundaries**: Validate inputs in dedicated `FormRequest` classes, authorize actions via `Policy` / `Gate`, and keep orchestration in Action/Service classes rather than bloated controllers.
3. **Eloquent Query Hygiene**: Prevent N+1 queries with eager loading (`Model::with([...])`) and enable `Model::preventLazyLoading(!app()->isProduction())` in dev/test; always define explicit `$fillable` allowlists (never `$guarded = []` on untrusted input).
4. **Background Reliability**: Dispatch emails, webhooks, and heavy imports to idempotent queued jobs with explicit `$tries`, `$backoff`, and `failed()` handlers.
"#,
    },
    // =========================================================================
    // 2. Backend, Frontend & Mobile Framework Specialists
    // =========================================================================
    BuiltinSkillDef {
        name: "nestjs",
        content: r#"---
name: "nestjs"
description: "NestJS enterprise architecture: feature modules, strict ValidationPipe DTOs, Guards/Interceptors/Filters, typed ConfigService, and modular testing (Jeffallan/claude-skills)."
category: "backend"
kind: "reference"
globs: ["nest-cli.json", "**/*.module.ts", "**/*.controller.ts"]
triggers: ["nestjs", "nest.js", "nest-cli", "class-validator", "validationpipe", "nestjs guard", "nestjs module"]
always_apply: false
---

# NestJS Engineering Standards

## Invariants
1. **Strict Boundary Validation**: Register a global `ValidationPipe({ whitelist: true, forbidNonWhitelisted: true, transform: true })` and type every controller body/query/param with explicit DTO classes.
2. **Cohesive Feature Modules**: Organize by domain feature (`users/`, `billing/`) exporting only the minimal service contract needed by sibling modules; eliminate circular module dependencies before resorting to `forwardRef`.
3. **Cross-Cutting Pipeline**: Keep controllers thin — enforce auth/RBAC in `Guard`s, response shaping/logging in `Interceptor`s, and uniform RFC 9457 error formatting in `ExceptionFilter`s.
4. **Validated Configuration**: Validate environment variables at boot via `ConfigModule.forRoot({ validate })` (Zod/Joi) so misconfiguration fails fast at startup rather than mid-request.
"#,
    },
    BuiltinSkillDef {
        name: "django",
        content: r#"---
name: "django"
description: "Django & DRF engineering: service-layer separation, select_related/prefetch_related query budgets, DRF serializers & permissions, atomic migrations, and deploy checks (Jeffallan/claude-skills)."
category: "backend"
kind: "reference"
globs: ["manage.py", "**/settings.py", "**/serializers.py"]
triggers: ["django", "drf", "django rest framework", "manage.py", "queryset", "select_related", "prefetch_related", "django migrations"]
always_apply: false
---

# Django & DRF Standards

## Invariants
1. **ORM Query Budgets**: Eliminate N+1 queries using `select_related()` (FK/OneToOne) and `prefetch_related()` (M2M/reverse FK), push aggregations into the DB (`annotate`, `F()`, `Q()`), and assert query counts in tests (`assertNumQueries`).
2. **Service / Selector Architecture**: Keep views and DRF `ViewSet`s thin; place write invariants inside `@transaction.atomic` service functions and read queries in dedicated selectors.
3. **DRF Security & Serialization**: Never use `fields = "__all__"` on user-writable serializers; explicitly declare `fields` and `read_only_fields`, attach explicit `permission_classes`, and paginate all list endpoints.
4. **Deployment & Migration Hygiene**: Keep migrations reversible and backward-compatible, isolate secrets via environment variables, and verify production readiness with `python manage.py check --deploy`.
"#,
    },
    BuiltinSkillDef {
        name: "vue",
        content: r#"---
name: "vue"
description: "Vue 3 engineering: <script setup lang='ts'>, Composition API composables, typed defineProps/defineEmits, Pinia storeToRefs, and reactivity hygiene (Jeffallan/claude-skills)."
category: "frontend"
kind: "reference"
globs: ["*.vue"]
triggers: ["vue", "vue3", "vue 3", "pinia", "composition api", "script setup", "storeToRefs", "v-model"]
always_apply: false
---

# Vue 3 Engineering Standards

## Invariants
1. **Composition API & Typed Macros**: Author SFCs with `<script setup lang="ts">`, type-based `defineProps<Props>()` / `defineEmits<Emits>()`, and `defineModel()` for clean two-way bindings.
2. **Reactivity Preservation**: Never destructure reactive objects or Pinia stores directly (breaks reactivity); use `storeToRefs(store)` for reactive state/getters while destructuring actions normally.
3. **Derived State Over Watchers**: Prefer pure `computed()` properties over `watch()` effects that mutate sibling refs. Always clean up timers/listeners in `onUnmounted` or `onWatcherCleanup`.
4. **List & Render Hygiene**: Never combine `v-if` and `v-for` on the same element; always bind stable unique domain IDs to `:key` (never array index on mutable lists).
"#,
    },
    BuiltinSkillDef {
        name: "nuxt",
        content: r#"---
name: "nuxt"
description: "Nuxt 3/4 fullstack architecture: SSR-safe useFetch/useAsyncData, Nitro server/api handlers, routeRules hybrid rendering, and runtimeConfig isolation (Jeffallan/claude-skills)."
category: "frontend"
kind: "reference"
globs: ["nuxt.config.*"]
triggers: ["nuxt", "nuxt3", "nuxt 3", "nitro", "useFetch", "useAsyncData", "runtimeConfig", "routeRules"]
always_apply: false
---

# Nuxt Full-Stack Standards

## Invariants
1. **SSR-Safe Data Fetching**: Fetch component data with `useFetch` or `useAsyncData` (with deterministic keys) so SSR payloads hydrate without double-fetching; reserve `$fetch` strictly for client event handlers and Nitro server routes.
2. **Secret Isolation (`runtimeConfig`)**: Keep private API secrets strictly at top-level `runtimeConfig` (server-only) and expose only non-sensitive values under `runtimeConfig.public`.
3. **Nitro Server Routes**: Validate inputs in `server/api/` handlers (`readValidatedBody` / `getValidatedQuery` with Zod) and throw structured errors via `createError({ statusCode, statusMessage })`.
4. **Hybrid Rendering**: Configure `routeRules` intentionally (prerender marketing routes, SWR/ISR content pages, SSR authenticated dashboards) and guard browser-only APIs inside `onMounted` or `import.meta.client`.
"#,
    },
    BuiltinSkillDef {
        name: "angular",
        content: r#"---
name: "angular"
description: "Modern Angular 18+ architecture: standalone components, Signals (signal/computed/effect), OnPush change detection, inject(), typed forms, and @defer (Jeffallan/claude-skills)."
category: "frontend"
kind: "reference"
globs: ["angular.json", "**/*.component.ts"]
triggers: ["angular", "angular signals", "standalone component", "onpush", "rxjs", "reactive forms", "ngrx"]
always_apply: false
---

# Modern Angular Standards

## Invariants
1. **Standalone & Signals First**: Build standalone components/directives/pipes (no new NgModules), use `signal()`, `computed()`, `input()`, and `output()` for synchronous reactive state, and `ChangeDetectionStrategy.OnPush` everywhere.
2. **Modern Control Flow & Injection**: Use built-in `@if`, `@for (...; track item.id)`, `@switch`, and `@defer` blocks, and prefer functional `inject(...)` over large constructor parameter lists.
3. **RxJS Discipline**: Reserve RxJS for async event/HTTP streams; bridge cleanly via `toSignal()` / `async` pipe and eliminate manual subscription leaks with `takeUntilDestroyed()`.
4. **Typed Reactive Forms**: Use strictly typed `FormGroup` / `FormControl` with non-nullable defaults rather than untyped template forms for complex workflows.
"#,
    },
    BuiltinSkillDef {
        name: "svelte",
        content: r#"---
name: "svelte"
description: "Svelte 5 Runes ($state, $derived, $effect, $props) and SvelteKit load functions, Form Actions, progressive enhancement, and SSR safety."
category: "frontend"
kind: "reference"
globs: ["*.svelte", "svelte.config.*"]
triggers: ["svelte", "svelte5", "sveltekit", "runes", "$state", "$derived", "$effect", "form actions"]
always_apply: false
---

# Svelte 5 & SvelteKit Standards

## Invariants
1. **Svelte 5 Runes Discipline**: Model local state with `$state`, pure derivations with `$derived` / `$derived.by`, and component contracts with `$props()`. Reserve `$effect` strictly for external DOM/subscription synchronization — never use `$effect` to synchronize derived state.
2. **SvelteKit Data & Mutations**: Load page data in `+page.server.ts` / `+page.ts` `load` functions and handle mutations via progressive Form Actions (`use:enhance`) with server-side schema validation and `fail(400, ...)` responses.
3. **Secret Boundary**: Import server secrets exclusively from `$env/static/private` or `$env/dynamic/private` inside `*.server.ts` files so Vite never bundles credentials into client chunks.
"#,
    },
    BuiltinSkillDef {
        name: "react-native",
        content: r#"---
name: "react-native"
description: "React Native & Expo engineering: New Architecture, FlashList virtualization, Reanimated UI-thread worklets, SafeArea/keyboard hygiene, and native accessibility (Jeffallan/claude-skills)."
category: "mobile"
kind: "reference"
globs: ["metro.config.*", "eas.json", "app.config.*"]
triggers: ["react-native", "react native", "expo", "flashlist", "reanimated", "metro.config", "eas build", "mobile app"]
always_apply: false
---

# React Native & Expo Standards

## Invariants
1. **List Virtualization**: Never render unbounded collections inside `ScrollView`; use `FlashList` (with `estimatedItemSize`) or `FlatList` with stable `keyExtractor` and memoized item rows.
2. **UI-Thread Animations**: Drive gesture and layout transitions on the UI thread with `react-native-reanimated` (`useSharedValue`, `useAnimatedStyle`) and `react-native-gesture-handler` rather than JS-bridge `Animated` loops.
3. **Platform & Layout Polish**: Wrap screens with `SafeAreaView` / `useSafeAreaInsets`, handle soft keyboards cleanly (`KeyboardAvoidingView` with platform behavior), enforce >= 44x44pt touch targets (`hitSlop`), and provide `accessibilityRole` + `accessibilityLabel`.
4. **Navigation & Secrets**: Use typed Expo Router / React Navigation params, store sensitive auth tokens in `expo-secure-store` / Keychain (never unencrypted `AsyncStorage`), and guard platform branches via `Platform.select`.
"#,
    },
    // =========================================================================
    // 3. API, Architecture, Infrastructure, Testing, Ops & Data/ML Specialists
    // =========================================================================
    BuiltinSkillDef {
        name: "graphql",
        content: r#"---
name: "graphql"
description: "GraphQL schema & server engineering: typed contracts, DataLoader N+1 batching, Relay cursor pagination, union errors, and query depth/complexity limits (Jeffallan/claude-skills)."
category: "api-architecture"
kind: "reference"
globs: ["*.graphql", "*.gql", ".graphqlrc*"]
triggers: ["graphql", "apollo", "dataloader", "relay pagination", "gql schema", "graphql resolver", "graphql federation"]
always_apply: false
---

# GraphQL Architect Standards

## Invariants
1. **N+1 Elimination via DataLoader**: Never issue per-item database queries inside field resolvers; instantiate request-scoped `DataLoader` batches inside GraphQL context to coalesce lookups and isolate per-user caches.
2. **Schema & Error Design**: Design schemas around client domain capabilities (not raw DB tables), use Relay-style cursor connections (`edges`, `pageInfo`) for lists, and model expected domain errors as typed payload unions rather than untyped top-level exceptions.
3. **Production Hardening**: Enforce query depth limits, cost/complexity budgets, persisted queries (or allowlists), and disable introspection in public production environments unless intentionally exposed.
4. **Authorization at Business Layer**: Enforce authentication and object-level authorization inside the service/domain layer invoked by resolvers, never relying solely on schema visibility.
"#,
    },
    BuiltinSkillDef {
        name: "websocket",
        content: r#"---
name: "websocket"
description: "Real-time WebSocket engineering: handshake auth, heartbeat ping/pong, jittered reconnect backoff, bounded backpressure queues, and idempotent framing (Jeffallan/claude-skills)."
category: "api-architecture"
kind: "reference"
globs: ["**/ws/**/*.ts", "**/websocket/**/*.ts", "**/ws/**/*.rs"]
triggers: ["websocket", "socket.io", "real-time", "realtime", "heartbeat", "reconnect backoff", "ws server", "sse vs websocket"]
always_apply: false
---

# WebSocket & Real-Time Engineering Standards

## Invariants
1. **Protocol Selection**: Use Server-Sent Events (SSE) when data flows strictly server → client; reserve WebSockets for low-latency bidirectional messaging or interactive collaboration.
2. **Lifecycle Resilience**:
   - Implement explicit application/protocol heartbeat (`ping`/`pong`) with dead-peer eviction timeouts so half-open TCP sockets never leak memory.
   - Reconnect clients with capped exponential backoff + random jitter to prevent thundering-herd storms after server restarts.
3. **Backpressure & Bounded Buffers**: Enforce per-connection bounded outbound queues (drop/coalesce slow consumers or disconnect with explicit close code) and validate every incoming JSON/binary frame against a strict schema + max payload size.
4. **Handshake Auth & Horizontal Scaling**: Authenticate during the upgrade handshake (short-lived token or secure cookie — never long-lived secrets in query logs), support idempotent message sequence IDs for resume, and use a pub/sub broker (Redis/NATS) across multi-instance deployments.
"#,
    },
    BuiltinSkillDef {
        name: "api-designer",
        content: r#"---
name: "api-designer"
description: "REST & HTTP API design contracts: resource modeling, RFC 9457 Problem Details, idempotency keys, cursor pagination, OpenAPI specs, and versioning (Jeffallan/claude-skills)."
category: "api-architecture"
kind: "workflow"
globs: []
triggers: ["api-designer", "api design", "rest api", "openapi", "rfc 9457", "problem details", "idempotency key", "rate limiting", "endpoint design"]
always_apply: false
---

# API Design Standards

## Invariants
1. **Resource-Oriented Semantics**: Use plural nouns (`/v1/orders/{id}/items`), accurate HTTP methods (`GET` safe/idempotent, `PUT`/`DELETE` idempotent, `POST` create/action, `PATCH` partial update), and exact status codes (`201` + `Location`, `202` async job, `204` empty, `409` conflict, `422` validation, `429` + `Retry-After`).
2. **Uniform Error Envelope (RFC 9457)**: Return `application/problem+json` (`type`, `title`, `status`, `detail`, `instance`, plus structured field `errors`) — never leak stack traces or internal SQL details.
3. **Reliability Contracts**:
   - Support `Idempotency-Key` headers on non-idempotent write endpoints (`POST /payments`, `POST /orders`).
   - Use opaque cursor pagination (`limit`, `cursor`, `next_cursor`) instead of unbounded lists or shifting `offset` pages.
4. **Evolution & Documentation**: Maintain an OpenAPI 3.1 contract as single source of truth; make additive backward-compatible changes by default and version breaking shifts explicitly.
"#,
    },
    BuiltinSkillDef {
        name: "architecture-designer",
        content: r#"---
name: "architecture-designer"
description: "Software & distributed systems architecture: modular monolith boundaries, ADRs, failure isolation (timeouts/circuit breakers/bulkheads), and data ownership (Jeffallan/claude-skills)."
category: "architecture"
kind: "workflow"
globs: []
triggers: ["architecture-designer", "system architecture", "system design", "microservices", "modular monolith", "adr", "circuit breaker", "distributed system", "c4 diagram"]
always_apply: false
---

# System Architecture Standards

## Invariants
1. **Modular Monolith Before Microservices**: Start with clean in-process module boundaries and explicit data ownership; split into network services only when independent scaling, fault isolation, or team deployment velocity justifies distributed complexity.
2. **Explicit Failure Isolation**: Every outbound network call must specify connect/read timeouts, bounded retries with jitter (only on idempotent operations), bulkheads/concurrency caps, and clear degradation behavior when dependencies fail.
3. **Single Writer Data Ownership**: Never allow two services to write to the same database tables; communicate cross-domain state changes via explicit APIs or transactional outbox events.
4. **Architecture Decision Records (ADRs)**: Capture irreversible choices (storage engine, auth topology, sync vs async boundaries) with context, rejected alternatives, and trade-offs in `.minicode/decisions.md` (`record_decision`).
"#,
    },
    BuiltinSkillDef {
        name: "kubernetes",
        content: r#"---
name: "kubernetes"
description: "Production Kubernetes & Helm standards: non-root securityContext, requests/limits, startup/readiness/liveness probes, PDBs, and default-deny NetworkPolicies (Jeffallan/claude-skills)."
category: "infrastructure"
kind: "reference"
globs: ["Chart.yaml", "kustomization.yaml", "**/k8s/**/*.yaml", "**/manifests/**/*.yaml"]
triggers: ["kubernetes", "k8s", "helm", "kustomize", "pod", "deployment yaml", "networkpolicy", "ingress", "kubectl"]
always_apply: false
---

# Kubernetes Production Standards

## Invariants
1. **Least-Privilege Pod Security**: Set `runAsNonRoot: true`, `allowPrivilegeEscalation: false`, `readOnlyRootFilesystem: true`, `capabilities: { drop: ["ALL"] }`, and `automountServiceAccountToken: false` unless the workload calls the K8s API.
2. **Resource Governance & Probes**: Always define explicit `resources.requests` and `limits` (avoid CPU limits only when justified; always set memory limits), plus distinct `startupProbe`, `readinessProbe` (traffic gating), and `livenessProbe` (deadlock recovery — never tie liveness to external DB health).
3. **Availability & Zero-Downtime Rollouts**: Configure `PodDisruptionBudget`, `topologySpreadConstraints` / anti-affinity, `terminationGracePeriodSeconds`, and a `preStop` drain hook for graceful SIGTERM shutdown.
4. **Network & Image Hygiene**: Pin immutable image digests (never `:latest`), enforce default-deny `NetworkPolicy` with explicit allow rules, and validate manifests with `helm template` / `kubectl apply --dry-run=client`.
"#,
    },
    BuiltinSkillDef {
        name: "terraform",
        content: r#"---
name: "terraform"
description: "Terraform & OpenTofu IaC engineering: remote state locking, pinned versions, minimal blast-radius modules, plan-before-apply, and zero hardcoded secrets (Jeffallan/claude-skills)."
category: "infrastructure"
kind: "reference"
globs: ["*.tf", "*.tfvars", "*.tftest.hcl"]
triggers: ["terraform", "opentofu", "hcl", "tfstate", "iac", "infrastructure as code", "terraform plan"]
always_apply: false
---

# Terraform / OpenTofu IaC Standards

## Invariants
1. **Pinned Reproducibility**: Pin `required_version`, every provider constraint (`~> x.y`), and every remote module ref/tag; commit `.terraform.lock.hcl` to version control.
2. **Remote Locked State & Blast Radius**: Store state in encrypted remote backends with locking (never commit `terraform.tfstate`); isolate environments (dev/staging/prod) and stateful foundations (networking/DB) from app compute layers.
3. **Secret Hygiene**: Mark sensitive variables/outputs `sensitive = true`, source runtime secrets from a secrets manager or OIDC federation, and never commit `.tfvars` files containing credentials.
4. **Deterministic Validation**: Format (`terraform fmt -check`), validate (`terraform validate`), lint (`tflint`), and inspect every `terraform plan` diff (checking unexpected `destroy`/`replace` actions and `lifecycle { prevent_destroy = true }` on stateful resources) before applying.
"#,
    },
    BuiltinSkillDef {
        name: "devops-cicd",
        content: r#"---
name: "devops-cicd"
description: "DevOps, CI/CD & SRE observability standards: least-privilege pinned pipelines, multi-stage builds, OpenTelemetry tracing, RED/USE SLOs, and safe rollbacks (Jeffallan/claude-skills)."
category: "devops"
kind: "workflow"
globs: []
triggers: ["devops-cicd", "github actions", "gitlab ci", "ci/cd", "pipeline", "observability", "opentelemetry", "prometheus", "slo", "sre", "monitoring"]
always_apply: false
---

# DevOps, CI/CD & SRE Observability Standards

## Invariants
1. **Secure Reproducible CI/CD**:
   - Declare minimal `permissions:` per job (default `contents: read`), pin third-party GitHub Actions to full commit SHAs, and prefer short-lived OIDC federation over static long-lived cloud keys.
   - Cache lockfile-keyed dependencies and fail fast (lint → typecheck → unit tests → build → integration/security gates).
2. **Container & Artifact Hygiene**: Use multi-stage builds with non-root distroless/alpine runtime images, pinned base digests, and `.dockerignore` to exclude `.git` and secrets.
3. **Actionable Observability**:
   - Emit structured JSON logs with `trace_id`, `request_id`, and `service` fields (never log raw PII, passwords, or auth headers).
   - Instrument **RED** metrics (Rate, Errors, Duration histograms) for services and **USE** metrics (Utilization, Saturation, Errors) for resources; alert on SLO error-budget burn rates rather than noisy CPU spikes.
4. **Progressive Delivery**: Ship behind feature flags or canary percentages with automated rollback triggers and runbook links on every high-severity alert.
"#,
    },
    BuiltinSkillDef {
        name: "playwright",
        content: r#"---
name: "playwright"
description: "Playwright E2E test engineering: semantic user-facing locators, web-first assertions, isolated contexts, zero arbitrary sleeps, and trace diagnostics (Jeffallan/claude-skills)."
category: "testing"
kind: "reference"
globs: ["playwright.config.*", "**/e2e/**/*.spec.*", "**/tests/**/*.spec.ts"]
triggers: ["playwright", "playwright.config", "getByRole", "e2e test", "browser test", "locator", "test.describe"]
always_apply: false
---

# Playwright E2E Engineering Standards

## Invariants
1. **User-Facing Resilient Locators**: Prioritize `getByRole`, `getByLabel`, `getByPlaceholder`, `getByText`, and `getByTestId` over brittle CSS class chains or XPath selectors.
2. **Web-First Auto-Retrying Assertions**: Always use async web-first assertions (`await expect(locator).toBeVisible()`, `toHaveText(...)`, `toHaveURL(...)`) instead of manual `isVisible()` snapshots or fixed `page.waitForTimeout(...)` sleeps.
3. **Strict Test Isolation**: Give every test a clean browser context and independent seed state (authenticate via reusable `storageState` setup projects rather than repeating UI login flows in every test).
4. **Actionable Diagnostics**: Enable `trace: "on-first-retry"`, `screenshot: "only-on-failure"`, and assert zero uncaught `pageerror` / console errors so CI failures diagnose in seconds.
"#,
    },
    BuiltinSkillDef {
        name: "data-ml",
        content: r#"---
name: "data-ml"
description: "Data engineering, Pandas/Polars vectorization, RAG hybrid retrieval (BM25 + dense + RRF), and ML pipeline reproducibility & leakage guards (Jeffallan/claude-skills)."
category: "data-ml"
kind: "reference"
globs: ["*.ipynb"]
triggers: ["data-ml", "pandas", "polars", "rag", "embeddings", "vector search", "ml pipeline", "fine-tuning", "scikit-learn", "pytorch", "chunking"]
always_apply: false
---

# Data Engineering, RAG & ML Pipeline Standards

## Invariants
1. **Vectorized DataFrames**: Replace Python `iterrows()` / row loops with vectorized Pandas/Polars expressions, explicit dtypes/schemas, and lazy streaming scans (`pl.scan_parquet`) for large datasets.
2. **Leakage-Free ML Pipelines**: Fit scalers, tokenizers, and encoders strictly on training folds inside `Pipeline` objects; lock random seeds, stratify imbalanced splits, and log exact dataset + config hashes per run.
3. **Production RAG Architecture**:
   - Combine lexical BM25 with dense embeddings using Reciprocal Rank Fusion (RRF) and optional cross-encoder reranking rather than single-vector cosine lookup alone.
   - Use structure-aware semantic chunking (respecting headings/code fences with metadata provenance) and measure recall@k + groundedness/faithfulness on a golden eval set before tuning prompts.
"#,
    },
    // =========================================================================
    // 4. Critical Reasoning & Adversarial Stress-Testing ("The Fool")
    // =========================================================================
    BuiltinSkillDef {
        name: "the-fool",
        content: r#"---
name: "the-fool"
description: "Structured 5-mode critical reasoning skill (Devil's Advocate, Pre-Mortem, Red Team, Socratic Questioning, Dialectic Synthesis) to stress-test plans, architectures, and decisions before building (Jeffallan/claude-skills)."
category: "quality"
kind: "workflow"
globs: []
triggers: ["the-fool", "devil's advocate", "devils advocate", "pre-mortem", "premortem", "red team", "stress test plan", "challenge assumptions", "critique architecture", "socratic", "dialectic"]
allowed_tools: ["ask_user", "read_file", "code_explore", "record_decision"]
always_apply: false
---

# The Fool — 5-Mode Adversarial & Critical Reasoning (`Jeffallan/claude-skills`)

Use this skill to eliminate sycophancy, surface blind spots, and stress-test architectures, specs, or strategic decisions **before** committing engineering time.

## Mandatory 4-Stage Protocol
1. **Steelman First**: Restate the user's proposal in its strongest, most charitable, logically coherent form (goals, constraints, core bet). Never attack a strawman.
2. **Select Analytical Mode** (match automatically from intent, or ask via `ask_user` if ambiguous):
   - **Devil's Advocate (Falsification)**: Argue the strongest counter-thesis to test which premises collapse under pressure.
   - **Pre-Mortem (Gary Klein Failure Analysis)**: Assume it is 6 months later and the system/launch failed catastrophically; work backward to identify the 3–5 most probable failure chains (operational, scaling, UX, data corruption, maintenance burden).
   - **Red Team (Adversarial Exploitation)**: Treat the design as a target; map abuse vectors, trust-boundary bypasses, race conditions, cost-amplification paths, and edge-case breakage.
   - **Socratic Questioning (Assumption Probe)**: Surface unexamined premises through 4–6 surgical questions that expose hidden trade-offs without lecturing.
   - **Dialectic Synthesis (Thesis → Antithesis → Synthesis)**: Pit the current design against its strongest structural opposite, extract the real invariant tension, and synthesize a third design that resolves both.
3. **Deliver 3–5 High-Impact Challenges**: Rank findings by blast radius and probability, citing concrete files, constraints, or failure mechanics — zero generic filler.
4. **Hardened Synthesis**: Propose concrete mitigations, kill criteria, or lightweight verification experiments and record accepted architectural invariants with `record_decision`.
"#,
    },
    // =========================================================================
    // 5. Additional Jeffallan/claude-skills Specialists (Embedded .md via include_str!)
    // =========================================================================
    BuiltinSkillDef {
        name: "rails",
        content: include_str!("../../tools/minikit/builtin_skills/rails/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "flask",
        content: include_str!("../../tools/minikit/builtin_skills/flask/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "spark-engineer",
        content: include_str!("../../tools/minikit/builtin_skills/spark-engineer/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "embedded-systems",
        content: include_str!("../../tools/minikit/builtin_skills/embedded-systems/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "prompt-engineer",
        content: include_str!("../../tools/minikit/builtin_skills/prompt-engineer/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "llm-architect",
        content: include_str!("../../tools/minikit/builtin_skills/llm-architect/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "fine-tuning-expert",
        content: include_str!("../../tools/minikit/builtin_skills/fine-tuning-expert/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "cloud-architect",
        content: include_str!("../../tools/minikit/builtin_skills/cloud-architect/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "test-master",
        content: include_str!("../../tools/minikit/builtin_skills/test-master/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "debugging-wizard",
        content: include_str!("../../tools/minikit/builtin_skills/debugging-wizard/SKILL.md"),
    },
    BuiltinSkillDef {
        name: "secure-code-guardian",
        content: include_str!("../../tools/minikit/builtin_skills/secure-code-guardian/SKILL.md"),
    },
];
