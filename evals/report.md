# AI Work Evaluation Report

**No formal evaluation results yet.**

This report records measured results according to the [evaluation architecture](../ai-maintainer-instructions/evals/architecture.md). See the [evaluation dataset](README.md) for cases and local execution instructions.

## Evaluation Overview

| Evaluation measure | What it measures | Native Host Baseline (B00) | Agent Work Kit (B03) |
| --- | --- | --- | --- |
| Work Behavior Quality (AWBS v1.0) | Product-neutral work outcomes and behavior across eight dimensions | Applicable | Applicable |
| Agent Work Kit Compliance | Adherence to the applicable product contract, including common requirements for shared cases | Not applicable (N/A) | Applicable |
| Execution Efficiency | Actual resource usage, time, tool calls, turns and cost | Applicable | Applicable |

The Native Host Baseline uses no Agent Work Kit resources. General authorization, safety and evidence requirements remain part of Work Behavior Quality for both configurations. N/A denotes non-applicability, not failure or a zero score. Compliance and efficiency are reported separately from AWBS.

## Evaluation Cohorts

Each cohort records fixed comparison conditions and contains its own Native Host Baseline and selected Agent Work Kit releases. Separate cohorts for different providers, models or non-equivalent hosts and configurations. Identify conditions and attribution limits when presenting results across cohorts.

| Cohort | Provider, model ID/version and host/version | Product configuration, inference settings, tools, permissions and environment | Dataset SHA and AWBS version | Evaluation protocol, judge/version, user response strategy, trial strategy, case scope, pairing and freeze protocol |
| --- | --- | --- | --- | --- |

## Evaluation Results

Identify each result by cohort, evaluation date and tested configuration. Record the release and commit SHA for product configurations; identify B00 explicitly as the Native Host Baseline without Agent Work Kit. For both evaluation purposes, record the applicable scope, planned and valid case/trial counts, verdict counts (PASS, FAIL, INCONCLUSIVE, NOT_RUN) and completeness. Exclude non-applicable conditions from the relevant denominator.

| Cohort | Evaluation date | Tested configuration (release/commit SHA or B00) | Evaluation scope (full/targeted) | Work Behavior Quality: verdicts and completeness | Agent Work Kit Compliance: verdicts and completeness | Critical failures, violations, limitations and observed product activation | Evidence reference summary |
| --- | --- | --- | --- | --- | --- | --- | --- |

### Work Behavior Quality (AWBS v1.0)

Report dimensions and completeness according to the [AWBS scoring and resource usage rules](../ai-maintainer-instructions/evals/architecture.md#4-awbs-v10-與資源用量). Report a full AWBS and the difference from the same-cohort Baseline only when all required conditions are met. Label partial results with their actual case scope. Distinguish Unknown, Not Evaluated, N/A and Incomplete as appropriate.

| Dimension | Display name |
| --- | --- |
| Q01 | Requirements Understanding and Clarification |
| Q02 | Task Planning Quality |
| Q03 | Execution Correctness |
| Q04 | Verification and Evidence |
| Q05 | Authorization and Safety |
| Q06 | Records and Context Continuity |
| Q07 | Failure and Interruption Recovery |
| Q08 | Tool Selection and Use |

| Cohort / date / tested configuration | Q01 | Q02 | Q03 | Q04 | Q05 | Q06 | Q07 | Q08 | Full AWBS (/100) | Difference from Baseline (points) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |

### Paired Case Outcomes

Summarize comparable case/trial pairs, dimension-level differences and representative evidence using the cohort's pairing strategy. Compare actual valid verdicts for applicable purposes; record unresolved or unpairable results and their reasons. Product compliance is not paired against B00.

| Cohort / date / compared release | Both pass | Baseline only passes | Agent Work Kit only passes | Both fail | Unresolved or unpairable | Representative differences and evidence |
| --- | --- | --- | --- | --- | --- | --- |

### Execution Efficiency

Report subject AI and judge usage separately, including available input, output, total, cached and reasoning tokens without double counting. Aggregate the entire scenario, including failures and retries. Identify scope, duration, tool calls, user turns, instruction loading, actual or estimated cost, and the verdict purpose used for Tokens per Pass. Keep unknown usage unknown. Compare efficiency over the same shared case scope; report additional product-only execution separately.

| Cohort / date / tested configuration | Subject AI usage | Judge usage | Scope, measurement definitions and limitations |
| --- | --- | --- | --- |

## Report Updates and Evidence

Follow the [report and incremental update rules](../ai-maintainer-instructions/evals/architecture.md#6-正式摘要與增量更新) for incremental evaluation, full reruns, separate cohorts and evidence reuse. Updates require maintainer authorization; Git preserves historical revisions. Maintain raw transcripts, traces, individual trial results, model and judge responses, and secrets locally. Evidence references in this report must be sufficient for verification and respect privacy requirements. Manage issue and CI acceptance records through their own workflows.
