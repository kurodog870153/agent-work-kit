---
name: Work root
description: Applies to any Work activity that creates, reads or changes formal Source, Discussion, TASK, Execution or Acceptance records; not applicable to work that keeps no formal records.
metadata:
  tags:
    - work-records
---

# Work root

1. [Required] Formal Source, Discussion, TASK, Execution, Attempt, Acceptance and Correction records are the only authority for state and history. Read and write them only through the Work CLI; never edit formal files by hand.
2. [Required] Persist confirmed requirements, decisions and work records in formal records. A technology, Skill or standard that is a formal requirement, constraint or confirmed decision must be recorded and must not be changed through dynamic instruction selection.
3. [Required] Never change a confirmed requirement, decision or acceptance condition without user confirmation. A change of context sources does not itself revise records; when it affects requirements, decisions, acceptance or results, review, approve and revise the dependent records.
4. [Required] The user's decision, the Host's permission and the approval of a formal candidate are independent. Bind approval to the candidate actually reviewed; an unapproved, invalid, conflicting or incomplete operation is not a success.
5. [Required] Published history and original evidence are immutable. Handle a mistake in a current record with a legal revision or a Correction. Never normalize historical bytes, forge approval or mark an unverified result as passed.
6. [Required] Work validates format, relations, versions, integrity, legal transitions and retention; it does not judge the truth of external reports, tool authorization or semantic acceptance. Accept only records of the current contract and offer no data migration.
7. [Required] Manage TASK Preview through the CLI at `.work/preview/task/{preview-id}.json`; never edit or delete that file directly. Approve the exact saved digest after reviewing resolved candidates and dependencies. On failed or uncertain Apply retain the Preview, inspect formal state and retry only the same approved digest if compatible. The CLI cleans up after confirmed success. Correction retains its separate candidate/approval contract; keep one working Correction Preview at `.work/preview/correction/{record-id}.json` and remove only after confirmed success. Neither is a formal record.
8. [Required] Use the appropriate stage Context (discussion progress, task planning-context, task preview-context, task context, acceptance requirement-context). Read original records and specific historical versions only as needed. Context is a transient projection, not a separate authority; latest Discussion never silently replaces pinned TASK specifications.
9. [Required] Do not modify or delete Work CLI's internal lock or temporary write file.
10. [Default] Choose operations from the need and the CLI's Help and contract. A CLI status query never decides the next step.
