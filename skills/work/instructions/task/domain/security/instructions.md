---
name: "Security boundaries"
description: "Use for affected trust boundaries, permissions, protected data, sensitive operations or untrusted inputs in any technology."
metadata:
  tags:
    - security
    - trust-boundary
---

# Security boundaries

1. [Required] Identify actual untrusted inputs, protected resources, principals, identity sources, permitted and denied outcomes, and audit needs. Enforce object-level authorization at a trusted operation boundary; a client owner field, UI hiding or route existence is not authorization.
2. [Default] Deny new nonpublic operations and data unless the confirmed contract permits the principal and conditions.
3. [Required] Public access and material changes to authorization require explicit user confirmation.
4. [Required] Use allowed request, update and output fields; do not bind untrusted input to permission or protected persistence fields. Validate syntactic and semantic input and resource limits, using trusted allowlists for dynamic paths, fields, fragments and sorts.
5. [Required] Preserve appropriate security controls for cross-origin, redirect, file, template, serialization, cryptographic and secret handling according to actual threats. Do not invent cryptographic algorithms or weaken protections to pass tests. Audit authentication, authorization, denial, sensitive operations and failures as applicable without disclosing credentials, secrets or unnecessary personal data; external scans or new security infrastructure require applicable authorization.
