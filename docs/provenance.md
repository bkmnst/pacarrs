# Provenance

This repository starts with a single snapshot extracted from
[bkmnst/ncv2rs](https://github.com/bkmnst/ncv2rs), revision
[`c95a710ba64a4df15297a1b9879864d4ba96ae28`](https://github.com/bkmnst/ncv2rs/tree/c95a710ba64a4df15297a1b9879864d4ba96ae28),
on 2026-11-28. The original repository and its history remain available.
Original copyright and third-party notices are retained.

The snapshot includes Pac-Man Arrangement and its complete local Cargo
dependency graph, both desktop backends, the 68000 and H8 verification tools,
replay inputs, release packaging and relevant research notes. Oracle and
comparison harness implementations are preserved unchanged.

Original-mode Pac-Man gameplay, its preview binary and associated tests,
collection-wide planning documents, agent merge tooling and Python bytecode
are omitted. Shared revision validation was moved out of the original-mode
module into `ncv2-core::program`. The ROM inspector retains generic commands;
its original-mode playfield command is omitted.

The root README, developer setup and CI artifact names are adapted to this
repository. Internal library names, game binary name, settings and save formats
are retained. Earlier research results describe measurements made in ncv2rs;
the extraction itself does not establish new platform or accuracy guarantees.

No ROM sets, captured RAM, EEPROM images or local build dependencies are
included. Existing application icons are retained with their documented
ROM-derived provenance; they are not covered by the source-code license.
