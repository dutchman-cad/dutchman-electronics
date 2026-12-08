# Eagle CAM reference inventory

We record one row per reference file, repeating the board name for a set.
Repository and commit must match `boards.tsv`. Files are supplied locally as
`$DUTCHMAN_EAGLE_GERBERS/<name>/<path>`. Tests fetch nothing. SHA-256 hashes
cover each file's exact bytes. ZIP references still need archive support;
we do not label them usable by extracting and silently changing their hash.

`usable` requires a verified publication, license, matching CAM revision and
successful read without unknown-command notes. Other statuses explain exclusions.
`unverified` with an empty path means we could not inspect the repository;
it does **not** mean no Gerbers were published. Current license entries name
the board's license only; CAM licensing remains unverified until inspection.
