# Instructions for coding agents

This repository is pacarrs, a static 68000-to-Rust translation project
with a 68000 test oracle that verifies behavioural equivalence. ROM data is
read at run time from a local copy and never committed.

Before any porting work, read `docs/porting-guide.md`. Its rules override
general habits from other projects.

## How work is done here

- **Tasks are long and you finish them.** A work package (porting a group
  of task handlers) takes hours. Do not end your turn after reading,
  tracing or planning, and do not hand back partial work. The loop is: read
  the listing, write the Rust, run the tests, fix, repeat, until every
  verification step in the guide passes.
- **Evidence comes from running the tests, not only from reading.** This
  repository has a 68000 oracle that runs the original code. When you are
  unsure what the original does, the answer is to write or run a
  differential test (`tests/routines.rs`, `tests/session.rs`), not to stop.
  "Never fabricate" means do not *claim* behaviour you have not verified;
  it does not mean stop working when something is not yet verified.
- **Stop early only at a real blocker**: something you cannot resolve
  yourself even after trying, such as a harness bug or a missing file
  outside the repository. Report it with the exact command and output.
  Work that is merely large, or dependencies that also need porting, are
  not blockers.

## Editing files

- If an edit or patch fails ("Failed to find expected lines", "no match"),
  the file differs from what you remembered. Re-read the exact region
  (`sed -n 'START,ENDp' FILE` or `grep -n`) and retry with the real text,
  or make the edit with a short Python script. A failed edit is never a
  reason to end the task.
- `cargo fmt` reformats code; re-read a file after formatting before
  patching it again.

## Environment

Use a stable Rust toolchain (1.85 or newer). See `docs/development.md`
for platform dependencies and optional ROM/capture environment variables.
Never commit ROMs, captures, EEPROM images or mismatch dumps.
