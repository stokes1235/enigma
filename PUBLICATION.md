# Sanitized 4.0 source snapshot

This snapshot contains the current server source, migrations, regression tests and custom client UI logic. Runtime configuration is an example: replace the MUIP token before use. Existing public upstream attribution is retained.

Excluded: personal databases and backups, raw captures and logs, runtime resource tables, original client resources, compiled executables, build caches, local Git metadata and resource-processing helper scripts. Resource files must be provided separately for integration tests and runtime execution. The local working installation is unchanged.

The server battle engine previously passed 3500 tests plus 4 source-boundary checks. Those results apply to the working source before publication; a fresh public checkout requires matching local game tables to repeat integration tests.
