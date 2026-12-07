"""The (stage, predicate) key of a row result."""


def key(r):
    return (r.get("stage"), r.get("predicate"))
