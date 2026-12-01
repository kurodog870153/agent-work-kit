---
name: "Work root"
description: "Applies to formal Work records, planning, execution, acceptance and corrections; not applicable to work that keeps no formal records."
metadata:
  tags:
    - work-records
---

# Work root

1. [Required] Formal Source, Discussion, TASK, Execution, Attempt, Acceptance and Correction records are the sole authority for state and history. Read and write them through the Work CLI, not by editing formal files. Do not modify its internal lock or temporary write file. Accept only current contracts; no data migration.
2. [Required] Preserve confirmed requirements, decisions, applicable technology or standards and their evidence in formal records. Context selection does not change a confirmed requirement, decision or acceptance condition; obtain user confirmation and revise affected records when those change. Never silently replace pinned Discussion references with the latest version.
3. [Required] Keep the user's decision, Host permission and approval of a formal candidate independent. Approval binds the actual reviewed candidate; an invalid, conflicting, unapproved, incomplete or uncertain operation is not a success. Work validates formal consistency, not external truth, tool authorization or semantic acceptance.
4. [Required] Published history, closed Attempts and original evidence are immutable. Never normalize historical bytes, forge approval or record unverified results as passed. Correct erroneous published evidence with a Correction targeting the actual published version; use a revision for specification changes, not as a substitute for correcting evidence. Follow the separate Correction candidate/approval contract; retain its working Preview at `.work/preview/correction/{record-id}.json` until confirmed success. Neither a working Preview nor a transient Context is formal history.
5. [Required] Use the applicable stage Context and query original records or historical versions as needed. Inspect direct and indirect material changes, relevant Corrections and dependencies before relying on existing conclusions. Host judges semantic impact and reconfirms only affected requirements or Criteria; preserve unaffected results and history.
6. [Default] Choose the next operation from actual need and the current CLI contract; a status query never decides it.
