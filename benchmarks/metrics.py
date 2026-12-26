import json
import math
import statistics


def runs(value):
    count = int(value)
    if count < 1:
        raise ValueError("expected a positive run count")
    return count


def summarize(values):
    ordered = sorted(values)
    return {"median": statistics.median(ordered), "p95": ordered[math.ceil(len(ordered) * .95) - 1]}


def report(**series):
    print(json.dumps({"runs": len(next(iter(series.values()))),
                      **{key: summarize(values) for key, values in series.items()}}))
