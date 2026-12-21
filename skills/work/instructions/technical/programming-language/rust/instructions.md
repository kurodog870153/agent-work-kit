---
name: "Rust constraints and preferences"
description: "Use when Rust ownership, types, errors, safety, concurrency, public APIs or toolchain compatibility are affected; not applicable to non-Rust work."
metadata:
  tags:
    - rust
    - ownership
    - memory-safety
---

# Rust constraints and preferences

1. [Required] Preserve Rust toolchain, edition, MSRV, Cargo workspace, dependency resolution, supported targets, features, public type and trait contracts unless material change is confirmed.
2. [Default] Borrow when ownership is unnecessary: &str for UTF-8, &[T] for contiguous elements, &Path for filesystem paths, &T for other read-only values; mutable borrow for mutation, owned value for transfer. Require concrete containers only for necessary operations/ownership.
3. [Default] Resolve ownership/lifetime conflicts via appropriate borrowing, transfer and scopes; avoid unnecessary cloning, shared ownership and interior mutability; choose Rc/Arc for actual sharing and execution needs.
4. [Default] Use enums for mutually exclusive states, newtypes for materially distinct values, restricted fields/validated constructors for invariants; prevent invalid combinations instead of independent flags or unchecked primitives.
5. [Required] Preserve invariants across construction, mutation, conversion and deserialization; no unchecked path bypassing required validation.
6. [Required] Result for recoverable failures, Option for meaningful absence; preserve actionable errors; do not erase required failure distinctions using ok, unwrap_or_default or equivalents.
7. [Required] Do not use unwrap, expect, panic or unchecked indexing for expected recoverable failures; establish invariants or intended failure contracts for panic paths outside appropriate tests.
8. [Required] Use checked conversions where values may exceed representation; select checked/saturating/wrapping/overflowing arithmetic per semantics; preserve precision, units and rounding; no reliance on profile-dependent overflow for correctness.
9. [Required] Validate applicable index, slice, UTF-8 and platform boundaries; checked operations where validity is unestablished; preserve non-UTF-8 paths where supported.
10. [Required] Preserve resource ownership, release and cancellation. No Box::leak, mem::forget, ManuallyDrop or unchecked lifetime extension merely to avoid obligations; establish lifecycle guarantees without assuming destructors always run.
11. [Default] Narrowest necessary visibility, standard library and existing abstractions; introduce traits, generics, dependencies or modules for established needs only.
12. [Default] Prefer safe Rust and established safe abstractions.
13. [Required] Unsafe operations, unsafe traits and FFI need applicable validity, aliasing, provenance, lifetime, initialization, ownership and thread-safety obligations; document Safety contracts and local justifications; no transmute, unchecked operations or raw-pointer manipulation merely to bypass safety restrictions.
14. [Required] Preserve Send, Sync and synchronization; no unsafe trait implementation to silence failures; establish necessary lock ordering, async lock scope, cancellation and shared-state consistency; preserve invariants on panic/poison recovery.
15. [Required] No conditional compilation, test-only behavior, debug_assert or profile changes to bypass required production behavior/safety checks.
16. [Required] Obtain actual compilation and applicable build/lint/test/safety evidence across affected supported targets, profiles and features; distinguish cargo check, executable builds, runtime tests and dynamic safety analysis; do not overclaim soundness or coverage.
