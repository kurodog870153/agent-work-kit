---
name: "Work root"
description: "Applies to evaluating formal Work capabilities before records exist, and to formal records, planning, execution, acceptance, corrections and authorized offline record repair."
metadata:
  tags:
    - work-records
---

# Work root

## Capabilities

Apply Shared capability-awareness rules to the following independent purposes. Ordinary work without material formal-record value does not require Work records.

| Capability | Recommend when |
| --- | --- |
| Discussion | Requirements, questions, answers or material decisions need durable discussion history. |
| TASK | Confirmed work needs formal deliverables, criteria, planning or specification revision. Preview and review are subordinate planning operations, not separate capability choices. |
| Execution | An approved formal TASK needs authorized implementation and execution evidence. |
| Acceptance | A TASK or requirement needs a formal, evidence-based acceptance conclusion, including direct requirement acceptance. |
| Correction | Erroneous published evidence or conclusions need a formal correction without rewriting history. |
| Record repair | Incompatible or damaged stored record data needs explicitly authorized offline repair using current contracts. |

## Project root

1. [Required] Identify the actual existing project directory. For each Work command that uses the store, pass that directory's absolute path as `--project-root`. Never pass `.work` itself or rely on the current directory, a parent directory or the Git root to select the project.
2. [Required] Use that same Project Root for formal records, TASK Preview, Correction Preview and execution logs. All these paths are relative to the Project Root. Work CLI manages `.work/records/`, `.work/lock`, `.work/preview/task/`, `.work/preview-generation` and `.work/write.tmp`. Host manages `.work/preview/correction/` and `.work/log/`. Create Host directories only as needed and verify they stay within the project's physical `.work` directory before writing.
3. [Required] A read of an absent `.work` does not initialize the store. Work creates storage as needed for valid writes. Stop affected operations on path errors, including unexpected entry types or links in managed paths, and report the actual diagnostic. Do not treat a failed read as an empty store or retry against another root.
4. [Required] Work uses only the project's `.work` store and does not inspect older data outside it. If older history is needed, have the user confirm its location. Handle any transfer as separately authorized offline work with writers isolated, original data backed up and the copy verified for consistency before replacement.

## Formal record rules

1. [Required] Formal Discussion, TASK, Execution, Attempt, Acceptance and Correction records are the sole authority for state and history. Read and write them through the Work CLI for normal operations, not by editing formal files. Do not modify its internal lock or temporary write file. Accept only current contracts; no version-based data migration. For authorized offline repair, preserve an original backup and isolate all writers, work on a copy, use current Record contracts and record validation/sealing, then verify original meaning, evidence, pinned versions and cross-record consistency before any separately authorized replacement. A new integrity digest is not approval or proof of truth; if consistency cannot be established, do not replace or claim success.
2. [Required] Preserve confirmed requirements, decisions, applicable technology or standards and their evidence in formal records. Context selection does not change a confirmed requirement, decision or acceptance condition; obtain user confirmation and revise affected records when those change. Never silently replace pinned Discussion references with the latest version.
3. [Required] Keep the user's decision, Host permission and approval of a formal candidate independent. Approval binds the actual reviewed candidate; an invalid, conflicting, unapproved, incomplete or uncertain operation is not a success. Work validates formal consistency, not external truth, tool authorization or semantic acceptance.
4. [Required] For normal operations, published history, closed Attempts and original request text are immutable. The explicitly authorized offline repair in rule 1 is not a normal operation; preserve original bytes in the backup and do not invent or alter historical meaning, evidence or approval. Never forge approval or record unverified results as passed. Removing obsolete Source fields alone does not establish valid Discussion/TASK history; do not invent missing Discussion, references or evidence. Digest mismatch only compares the current canonical content, not historical authenticity. Correct erroneous published evidence with a Correction targeting the actual published version; use a Discussion Round or TASK revision for requirement or specification changes. Follow the separate Correction candidate/approval contract; retain its working Preview at `.work/preview/correction/{record-id}.json` until confirmed success. Neither a working Preview nor a query-only Derived Field is formal history.
5. [Required] Query only the formal records, exact versions, relationships and fields needed for the operation. Use status for bounded counts, each record group's list for IDs, and get for requested root fields. Discover legal filters and field choices through the current command description. Stored Fields are authoritative; `--fields all` returns stored fields only. Request Derived Fields explicitly at the latest formal version; selected nested values are returned whole. Task Preview has query-only conflict and changes and uses Preview ID and Digest. Before a formal write, obtain the applicable current expected Version or Digest; preserve pinned versions and actual historical evidence. Treat corruption or read failure as an error. Inspect pinned references, direct and indirect material changes, Corrections and prerequisites before relying on existing conclusions. Host judges semantic impact and reconfirms only affected requirements or Criteria; preserve unaffected results and history.
6. [Default] Choose the next operation from actual need and the current CLI contract; a status query never decides it.
7. [Required] For explicitly authorized offline repair, discover the current validate and seal contracts for the affected Artifact. Validate and seal operate on individual inputs without a store or `--project-root`. Read the sealed record from the typed payload and verify its Artifact contract before saving it to the isolated copy. Follow the backup, verification and replacement rules above.
