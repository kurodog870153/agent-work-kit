from ..models.context import WorkflowKind
from .markdown import UNAVAILABLE, commit, display, join, link, literal, number, run, status, table, web_root


def workflow_information(data):
    context = data.context
    root = web_root(context.repository)
    rows = [
        ("Event", literal(context.event)), ("Ref", literal(context.ref)),
        ("Commit", commit(context.repository, context.commit)),
        ("Run", link(number(context.run_id), run(context.repository, context.run_id))),
        ("Attempt", number(context.attempt)),
        ("Summary Python Version", literal(context.python_version)),
    ]
    if context.kind in (WorkflowKind.PR, WorkflowKind.CREDENTIALS):
        pr = context.pr_number
        rows.extend((
            ("Pull Request", link(f"#{pr}", f"{root}/pull/{pr}" if root else None)
             if type(pr) is int and pr > 0 else UNAVAILABLE),
            ("Head Branch", literal(context.pr_head_branch)),
            ("Head Commit", commit(context.repository, context.pr_head_sha)),
            ("Base Branch", literal(context.pr_base_branch)),
        ))
    if context.kind is WorkflowKind.CREDENTIALS:
        rows.append(("Trusted Workflow Commit", commit(context.repository, context.trusted_sha)))
    return join(f"**Validation Result: {display(data.outcome, status)}**",
                f"**Summary Completeness: {status(data.completeness)}**",
                table(("Workflow Information", "Value"), rows))
