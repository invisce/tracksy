"""Read-only chronological evaluation. Use --pooled for the current other-track prior."""
import argparse
from collections import defaultdict
from contextlib import closing
import heapq
import json
import math
from pathlib import Path
import sqlite3


def probability(counts):
    positive, negative = counts
    return (positive + 2) / (positive + negative + 4)


def pooled_probability(counts, global_counts):
    positive, negative = counts
    others = [total - own for total, own in zip(global_counts, counts)]
    assert min(others) >= 0
    return (positive + 4 * probability(others)) / (positive + negative + 4)


def metrics(predictions):
    if not predictions:
        return None
    return {
        "examples": len(predictions),
        "positives": sum(y for _, y in predictions),
        "brier": sum((p - y) ** 2 for p, y in predictions) / len(predictions),
        "log_loss": -sum(y * math.log(p) + (1 - y) * math.log1p(-p)
                         for p, y in predictions) / len(predictions),
    }


def evaluate(rows, pooled=False):
    # The label matches learned_preferences; unfinished and neutral visits are excluded.
    labels = []
    invalid = 0
    for row in rows:
        ident, track, start, end, normal, overlap, skip = row
        if end is None:
            continue
        if (end < start or normal < 0 or overlap < 0 or skip not in (0, 1)
                or (skip and normal + overlap >= 30_000)):
            invalid += 1
            continue
        if normal + overlap >= 30_000 or skip:
            labels.append((start, str(ident), str(track), end, int(normal + overlap >= 30_000)))
    labels.sort()
    # Hold out the last fifth of start times, keeping simultaneous starts together.
    split = labels[int(len(labels) * 0.8)][0] if labels else None
    tracks = defaultdict(lambda: [0, 0])
    global_counts = [0, 0]
    pending = []
    all_baseline, paired_baseline, model = [], [], []
    online_model, online_baseline = [], []
    holdout, neutral_prior = [], []
    for start, ident, track, end, label in labels:
        # A play's eventual outcome cannot train predictions made before it ended.
        while pending and pending[0][0] < start:
            _, prior_id, prior_track, prior_label = heapq.heappop(pending)
            tracks[prior_track][1 - prior_label] += 1
            global_counts[1 - prior_label] += 1
        baseline = probability(global_counts)
        eligible = sum(tracks[track]) >= 3
        prediction = (pooled_probability(tracks[track], global_counts) if pooled
                      else probability(tracks[track])) if eligible else None
        if eligible:
            online_model.append((prediction, label))
            online_baseline.append((baseline, label))
        if start >= split:
            holdout.append(label)
            all_baseline.append((baseline, label))
            if eligible:
                model.append((prediction, label))
                neutral_prior.append((probability(tracks[track]), label))
                paired_baseline.append((baseline, label))
        heapq.heappush(pending, (end, ident, track, label))
    comparable = len(model) >= 20 and len({y for _, y in model}) == 2
    report = {
        "method": "Prequential final-fifth holdout; train only on outcomes ended before each prediction",
        "label": "Ended play with >=30s heard is positive; early skip is negative; neutral visits excluded",
        "labelled_plays": len(labels), "invalid_rows_excluded": invalid,
        "holdout_plays": len(holdout), "eligible_predictions": len(model),
        "coverage": len(model) / len(holdout) if holdout else 0,
        "track_model": metrics(model), "global_baseline_same_plays": metrics(paired_baseline),
        "global_baseline_all_holdout": metrics(all_baseline),
        "all_causal_predictions": {"track_model": metrics(online_model),
                                   "global_baseline_same_plays": metrics(online_baseline)},
        "assessment": "Descriptive comparison only; no general accuracy claim" if comparable
                      else "Insufficient held-out predictions or class diversity for an accuracy comparison",
    }
    if pooled:
        report["model_version"] = "other-track-prior-v2"
        report["neutral_prior_same_plays"] = metrics(neutral_prior)
    return report


def self_check():
    assert probability([0, 0]) == 0.5
    rows = [(str(i), "track", i * 100, i * 100 + 10, 30_000, 0, 0) for i in range(10)]
    report = evaluate(rows)
    assert report["eligible_predictions"] == 2
    assert report["all_causal_predictions"]["track_model"]["examples"] == 7
    assert report["track_model"]["brier"] < 0.25
    # Future/simultaneous outcomes must not leak, even when earlier starts are labelled.
    future = [(str(i), "track", i * 100, 100_000, 30_000, 0, 0) for i in range(10)]
    assert evaluate(future)["eligible_predictions"] == 0
    assert evaluate(future)["all_causal_predictions"]["track_model"] is None
    simultaneous = [(str(i), "track", 0, 0, 30_000, 0, 0) for i in range(10)]
    assert evaluate(simultaneous)["eligible_predictions"] == 0
    neutral = [("n", "track", 0, 1, 1000, 0, 0), ("u", "track", 0, None, 40_000, 0, 0)]
    assert evaluate(neutral)["labelled_plays"] == 0
    assert evaluate([("bad", "track", 0, 1, 30_000, 0, 1)])["invalid_rows_excluded"] == 1
    assert metrics([(0.5, 1), (0.5, 0)])["brier"] == 0.25
    assert evaluate([])["track_model"] is None
    assert pooled_probability([3, 0], [3, 0]) == probability([3, 0])
    assert pooled_probability([3, 0], [23, 0]) > probability([3, 0])
    assert pooled_probability([3, 0], [3, 20]) < probability([3, 0])
    assert evaluate(future, pooled=True)["eligible_predictions"] == 0
    assert evaluate(simultaneous, pooled=True)["eligible_predictions"] == 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path, nargs="?")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--recovered-history", action="store_true")
    parser.add_argument("--pooled", action="store_true", help="Evaluate the current other-track prior; default reproduces the original neutral prior")
    args = parser.parse_args()
    self_check()
    if args.database:
        with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro", uri=True)) as db:
            if db.execute("PRAGMA quick_check").fetchall() != [("ok",)]:
                raise RuntimeError("Database failed integrity checks; evaluation stopped")
            rows = db.execute("SELECT id,track_id,started_at,ended_at,listened_ms,overlap_ms,early_skip "
                              "FROM listening_plays").fetchall()
        report = evaluate(rows, pooled=args.pooled)
        report["history_limit"] = ("Recovered subset; missing plays can bias every metric. Full-history accuracy is unverified."
                                   if args.recovered_history else "Observed local history only; labels measure listening, not preference intent.")
        content = json.dumps(report, indent=2) + "\n"
        if args.output:
            args.output.write_text(content, encoding="utf-8")
        print(content)
    else:
        print("Self-check passed")
