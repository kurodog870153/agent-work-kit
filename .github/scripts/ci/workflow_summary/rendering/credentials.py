from .markdown import join, results, scope


def credentials_section(data, index):
    item = data.credentials
    return [join(results((item.result,)), scope("Validation Scope", item.scope))]
