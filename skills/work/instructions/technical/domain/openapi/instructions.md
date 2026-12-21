---
name: "OpenAPI documentation contracts"
description: "Use for affected HTTP API documentation when the target already has usable Swagger/OpenAPI dependencies and configuration, or an explicit requirement establishes them; not applicable merely because a Controller changes."
metadata:
  tags:
    - openapi
    - swagger
---

# OpenAPI documentation contracts

1. [Required] Do not introduce Swagger/OpenAPI dependencies, generators, configuration or tools merely to document ordinary Controller changes. When documentation applies, cover the complete affected operation, including existing gaps in that operation: purpose, identity, tags, parameters, request and response bodies, all identifiable success/error responses, security, deprecation and all directly or transitively referenced schema/field semantics. Document material names, locations, requiredness, nullability, formats, ranges, read/write meaning and examples in the project's actual documentation source; omit irrelevant optional metadata.
2. [Required] Keep documentation consistent with real validation, authorization, serialization, status/media type, generics, nullability and consumer compatibility. Cover affected transitive schemas; change generated documentation through its authoritative source.
3. [Required] Necessary evidence includes an actual generated or loaded OpenAPI contract with resolvable references and affected operation/schema/status/media-type consistency; review semantic clarity and examples as well as structural checks. Do not claim documentation is verified solely by compilation or annotations.
