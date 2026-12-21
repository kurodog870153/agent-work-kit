---
name: "Spring Boot conventions"
description: "Use for affected Spring Boot or Spring MVC behavior and applicable Spring architecture; not applicable when those frameworks are absent."
metadata:
  tags:
    - spring-boot
    - spring
---

# Spring Boot conventions

1. [Default] In Spring MVC, use Collection for general multi-value RequestParam, List when order/indexing matters and Set for uniqueness; preserve actual binding and serialization contracts.
2. [Required] Apply the four-layer Controller → Business Service → Persistence Service → Database Access Layer architecture only when already applicable or expressly confirmed. Controllers own transport, input validation, current-user information and request/response conversion, and call Business Services rather than lower layers. Business Services own use-case rules, orchestration and transaction boundaries without directly querying or persisting. Persistence Services encapsulate data operations through the Database Access Layer without business rules, orchestration or transaction ownership; Database Access only queries and persists. Business Services must not access Controller, HTTP Session or security-framework context directly. Do not apply this architecture to other projects by inference.
3. [Default] In the four-layer architecture follow existing naming and packages; absent an established convention use Controller, Service (or BusinessService when Service already means data operations), PersistenceService, Repository for JPA or Mapper for MyBatis, with no I prefix and Impl suffix where needed. Prefer controller/<feature>, service/business/<feature>, service/persistence/<feature>, repository/<feature> or mapper/<feature> absent an established convention. Pass only the needed current-user ID unless the use case needs an existing user object.
