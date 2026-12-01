---
name: "Lombok preferences and generated contracts"
description: "Use when affected Java code uses Lombok or its introduction is proposed; not applicable to Java without Lombok."
metadata:
  tags:
    - lombok
    - generated-api
---

# Lombok preferences and generated contracts

1. [Default] Use Lombok only with working project annotation processing and conventions; do not use it where project conventions or lombok.config prohibit it. Introducing it, changing configuration or changing its generated public contract must respect existing requirements and authorization; prefer explicit code when generation obscures lifecycle or type behavior.
2. [Required] Limit new or affected Lombok annotations to this set unless a justified exception is confirmed: `@Getter`, `@Setter`, `@RequiredArgsConstructor`, `@NoArgsConstructor`, `@AllArgsConstructor`, `@Value`, `@Builder`, `@Builder.Default`, `@Singular`, `@With`, `@EqualsAndHashCode`, `@ToString`, `@Slf4j`, `@Jacksonized`. Do not use `@Data`, `@NonNull`, class-level `@Setter`, forced no-argument constructors or annotations outside this set without a confirmed exception documenting the generated behavior, object validity, affected boundaries and direct verification. Do not repeat confirmation of an already confirmed exception.
3. [Required] Treat generated public/protected methods and constructors as API. Assess source and binary compatibility, mutability, equality, serialization and object validity for affected generated behavior; Use a field allowlist for generated toString; exclude secrets, personal data, relationships and cyclic/lazy fields. For generated equality, establish affected fields, inclusion and superclass behavior.
4. [Required] Review every exposed getter in a class-level Getter and use field-level setters for necessary mutability. Required-argument constructors cover required dependencies or immutable fields; no-argument constructors are framework-required at minimum visibility; all-argument constructors are limited to DTO/value-object constructor contracts. Value and With require appropriate immutable value semantics. Prefer records for applicable value objects and Builder on an explicit constructor or factory; class-level Builder requires reviewed input, visibility, defaults and validation. Verify Default/Singular unset, single, multiple and empty behavior when applicable; Jacksonized requires actual Jackson and a compatible Builder contract. Slf4j requires the existing SLF4J stack; do not introduce logging dependencies for an annotation.
5. [Required] For entities, restrict generated behavior to reviewed getters, necessary field-level setters and minimum-visibility framework-required construction. Other generated behavior requires a confirmed exception with evidence of identity, transient state, proxy, relationship and lifecycle correctness. Applicable Criteria must directly distinguish affected constructors, Builder, equality, toString and serialization behavior, not merely compilation.
