# Index performance investigation

## Existing installation

Read-only inspection of the existing main database reported 2,300,428,288 bytes and a 33,058,912-byte WAL. Approximate B-tree page traversal attributed 1,310,507,008 bytes to `files_fts_data`, 483,704,832 bytes to the files table, 320,876,544 bytes to its path primary-key index and 105,082,880 bytes to the unused root index. The inspection used an immutable connection and excluded uncheckpointed WAL contents. The running database could change during the inspection.

This explains substantial index storage consumption. It cannot establish the exact cause of the reported 2.2 GB reduction in free space. The database was not modified during inspection. Index migration removes the full-path FTS index and unused root index. Freed pages can remain in the database until explicit compaction.

## Desktop scan benchmark

One Windows run of the release executable scanned 10,000 synthetic files in 2.340 seconds. The FileSense process used 1.906 CPU seconds and reached a peak working set of 40,673,280 bytes. The median of 25 filename queries was 5.502 ms. The database occupied 5,877,760 bytes after checkpointing and included 30 demo files. WebView2 processes are excluded from the memory and CPU figures. The elapsed measurement includes polling and reflects this host's load. This run does not establish million-file performance.

Run `node scripts/benchmark-scan.mjs <project-relative-executable> 10000` with Node.js 22 or newer and WebView2 to reproduce the measurement. The script creates isolated synthetic data under `.tools/benchmarks`.

## Synthetic comparison

A single Windows run of `python scripts/benchmark-index.py --rows 20000` compared the old full-path FTS schema with the filename-only schema using Python's SQLite library. Each worker inserted identical synthetic paths in batches of 1,000 and checkpointed its WAL. Results were measured while a release build was running, so timing is sensitive to system load.

| Metric | v1 schema | v1.1 schema |
| --- | ---: | ---: |
| Database bytes | 12,738,560 | 6,791,168 |
| Insert time | 3.077 s | 2.088 s |
| CPU time | 2.750 s | 1.969 s |
| Median filename query | 2.613 ms | 2.441 ms |
| Median path LIKE query | 2.428 ms | 2.172 ms |
| Peak worker working set | 28,151,808 bytes | 28,061,696 bytes |

The measured database was 46.7% smaller and insertion took 32.1% less time in this run. These are synthetic schema results. Full-drive scanning, the bundled Rust SQLite build, real path distributions and workload timings can differ. Path searches use a LIKE scan in v1.1. A clean-machine million-file benchmark remains to be performed.

## Reproduce

Run the benchmark from the project root with Python 3.11 or newer. Temporary files are confined to `.tools/benchmarks`. To inspect a local index without changing it, run `python scripts/inspect-index.py <database>`. The script prints aggregate page usage only. Its immutable view excludes uncheckpointed WAL changes.
