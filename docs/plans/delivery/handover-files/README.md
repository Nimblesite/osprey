# Handover files: not for merging

Working files of the agents that prepared the release, only so that another machine can fetch them. Most scripts are CPython or shell with paths of the old container, so they can't go on `main`. [The plan](../finish-the-release.md) uses them. Delete this folder before PR 970 merges.

| Folder | What it holds |
| --- | --- |
| `auditor-round-38` | Issue 995: `u1.osp`, and `new.py`, `try3.py` and `rand.py`, which make more programs. Issue 992: `d1.osp`. `try3.py` reads its start from `try2.py`, which is `new.py` here or lost: the plan has all of its programs |
| `review-thread`, `type-checker` | The generators of the 7,000 programs, and the programs of the first review |
| `signature-breaks` | Four unchecked break patches, no longer needed |
| `match-search-3` | Match checking generated from Lean: patch, cases, what is left |
| `deezl-python-checks` | The eight CPython scripts to port |
| `dart-check-speed` | Issue 973: measurements and scripts |
| `ci-rules` | The run that takes each check out of the proof kernel: 135 of 574 answered |
| `builder`, `fiber-batch-1`, `vacuity`, `older`, `windows-runtime`, `attacks`, `scores` | Older drafts and notes. Check each against the branch first: many no longer apply |
