# Arrangement code survey

> Research retained from ncv2rs. Measurements below describe the original
> experiments. For current portable setup, see [development](../development.md);
> any `.deps/env.sh` in command examples is an optional local path setup.


The three Arrangement game roots share board and task services. The collection
shell also runs alongside them. The game-root closures share 57 routine
entries, all below `0x20000`. No pair of Arrangement roots shares a routine
entry at or above that boundary. The `0x3dfda–0x3fc8e` task family belongs to Pac-Man Arrangement’s
launch path.

**Verified** below means verified against the original program, the recorded
session, or the named Rust source. **Inferred** denotes a responsibility,
reachability interpretation, or crate recommendation. All addresses are hex.
The local 1 MiB program used for the survey has SHA-256
`960a180b7c9696103e5313b691e8aae7b2f81916c79892b830ca72d93bf5af27`
(verified with `sha256sum "$NCV2_MAINCPU"`).

## Entry points and method

**Verified.** The sequencer's call at `25922` dispatches with the game ID
from the same task field it copies to `fp@(190)`. The separate call at
`25b0c` uses `fp@(190)` directly. Both tables dispatch to `3440e`,
`45dcc` and `badce` in game ID order.
Pac-Man uses `34438` in original mode and calls `855e4` to install
`85628` in Arrangement. `85628` installs its steady-state successor
`8536c`. Dig Dug installs `bae1a` or `bafcc` in the same launcher.
Rally-X installs `45df0` in both modes. At `45e46` the root tests
`fp@(192)`, branches over the extra spawn if zero, and otherwise installs
`45042` at `45e5a`. The shared root then changes to `45ed2`.
Further tests at `46002`, `46030` and `460cc` change setup; the
Arrangement is integrated into the shared state machine. Evidence:
`flow 255b0 3440e 855e4 85628 45dcc 45df0 45042 45ed2 badce`,
`raw 25928-25934` and `raw 25b14-25b20`.

**Verified method.** `handlers` walks direct calls, jumps and local
branches from the supplied entries. A store of a code address into a task's
+28 creates another entry. It repeats this over discovered entries until no
new address enters the worklist. A4 and A5 are the allocation and scheduler
registers. Other task-pointer registers are admitted at reviewed alias
sites. For example, `flow bd178` traces A1 at `bd1b6` through two parent
links. Same-width inline BRA tables contribute their branch slots. Indexed
pointer tables, signed displacement tables and scripted callbacks use
reviewed layouts. For example, `flow 4e116` and `raw 4e184-4e194`
show the masked Rally-X index, while `flow d053c e23d4` and
`raw d0414-d0440` show a code-pointer array followed by level-data
pointers. Dig Dug's `d058c` uses the index from `e247a`. Treating the
adjacent data pointers as handlers introduces entries in data. The resolver
also follows matching synthetic returns, such as the VDP print stub at
`86f18` with continuation `86f4c` and stack restore at `841de`.
Inspect these with `flow 86e76 86f4c 841ce`.

**Verified scope.** Counts are unique routine entry addresses and unique
instruction-start PCs. A routine entry is a seed, call destination, absolute
tail destination or installed handler. Local branch targets and synthetic
continuations are counted in their containing traversal. Shared suffixes
can therefore overlap. Code regions below are 64 KiB bins with instruction
counts. They describe where reached instructions lie and include shared
board code. `--variant` specializes adjacent word-test and EQ/NE branches
on `fp@(192)`. Other branch outcomes are unioned, including choices by
round, player, difficulty and task-allocation success. `--shell-only` keeps
the system and shell closure through its own tasks and cuts the two game
calls. Game roots are scanned independently.

**Limits.** The closure is exact for its recovered edges. It is a candidate
inventory for runtime coverage. The decoder does not propagate arbitrary
RAM or prove that an indexed state occurs in a playable session.
`handlers --json` reports unresolved sites. `17b52` is the remaining
indirect transfer in these scans. It restores a board-service continuation
saved through RAM at `400610` (verified with `flow 2000 17894 17a30`).
Taking the reset continuation would enter the board bootstrap, which is
outside the game task census. The service/reset body still contributes
instructions when reached by a direct game dependency. Pac-Man Arrangement
also reports 28 computed +28 writes, and Rally-X reports three in original
and two in Arrangement. For example, `85446` and `42eba` load from task
locals. The supplied Pac-Man trace adds no missing game entry through those
sites. Targets of unexercised restore paths remain open.

## Six variant inventories

**Verified.** Commands used for the inventory and the separate bootstrap
scan follow. The JSON includes the installing instruction PCs and the
routine-entry set.

```sh
source .deps/env.sh
python3 tools/re/m68k.py handlers 3440e --variant original --json
python3 tools/re/m68k.py handlers 3440e --variant arrangement --json
python3 tools/re/m68k.py handlers 45dcc --variant original --json
python3 tools/re/m68k.py handlers 45dcc --variant arrangement --json
python3 tools/re/m68k.py handlers badce --variant original --json
python3 tools/re/m68k.py handlers badce --variant arrangement --json
python3 tools/re/m68k.py handlers 26c0 --shell-only --json
```

| Scope | Routines | Instructions | Handlers | 64 KiB region start and instruction count |
|---|---:|---:|---:|---|
| Pac-Man original | 256 | 8089 | 19 | `00000=644` `10000=987` `30000=6458` |
| Pac-Man Arrangement | 660 | 34218 | 446 | `00000=656` `10000=961` `30000=1678` `40000=987` `80000=10526` `90000=10501` `a0000=1359` `b0000=7550` |
| Rally-X original | 172 | 6898 | 68 | `00000=202` `10000=842` `40000=5685` `50000=169` |
| Rally-X Arrangement | 230 | 9538 | 108 | `00000=289` `10000=872` `40000=8208` `50000=169` |
| Dig Dug original | 296 | 9467 | 95 | `00000=141` `10000=814` `b0000=4324` `c0000=4188` |
| Dig Dug Arrangement | 774 | 20683 | 293 | `00000=367` `10000=805` `b0000=210` `c0000=6228` `d0000=4350` `e0000=8723` |
| System and shell | 201 | 7628 | 66 | `00000=767` `10000=1349` `20000=4460` `30000=553` `40000=161` `b0000=184` `c0000=154` |

### Pac-Man original handlers

```text
0036dc 003726 014802 034438 0358c8 036752 0374fc 03752c 037540 037cb2 038264 03cfd4
03d0d8 03d2a2 03d7b6 03d86a 03d8b2 03d8f2 03d99e
```

### Pac-Man Arrangement handlers

```text
0036dc 03dfda 03e396 03e49c 03e538 03e670 03e6d4 03e738 03e79c 03e960 03eaa8 03edc2
03f040 03f0ae 03f11c 03f18a 03f49c 03f51c 03f59c 03f5fa 03f63e 03f6c8 03f74a 03f7ca
03f84c 03f8c6 03f94c 03fb8a 03fc46 03fc8e 04055c 040cfc 040da0 041178 041302 08426a
084d98 08536c 08543e 08546c 085628 0858b6 085914 085a6c 085a8e 086978 086e76 086ea0
087052 087976 087996 087a12 087a98 087b32 087b72 087cd0 087d18 087d42 087d80 088384
088856 0889e6 088a40 088bc8 088cb8 088d2c 088d6c 088dd6 088e96 088ed8 088fd2 0893f6
08940e 089536 089832 089858 089890 08989e 0898cc 08c114 08c63c 08c64a 08c7be 08c9c6
08ca06 08cac8 08cb12 08cbf6 08cd1a 08cdf2 08ce58 08cf5e 08cfbe 08d104 08d1bc 08d3bc
08d4ea 08d604 08d6ee 08d796 08d7a4 08da06 08da66 08dc20 08dc76 08dcd8 08dd02 08de4a
08de74 08defc 08e040 08e1d4 08e23c 08e276 08e314 08e3e8 08e568 08ede2 08f26a 08f2e6
08f346 08f3b2 08f3f0 08f420 08f57e 08f5b6 08f5d6 08f636 08f73c 08f864 08f894 08f8e0
08f908 08f95a 08f968 08f9ec 08fa92 08faa0 08fab6 08fac4 08fae8 08fb22 08fb56 08fb86
08fbaa 08fbb8 08fbdc 08fc16 08fc5c 08fc8a 08fcae 08fcbc 08fcee 08fd1e 08fd52 08fd76
08fd84 08fda8 08fde2 08fe16 08fe46 08fe6a 08fe78 08fe9c 08fed6 08ff1c 08ff4a 08ff6e
08ff7c 08ffae 08ffde 090012 0900d4 090314 09042e 0906a0 0906aa 0908b4 09090c 0909b4
0909e6 090b4e 091b90 091cec 091e88 09200c 09321c 09341e 093538 09356c 093592 0937f8
09398a 093a26 093a8c 093b18 093bb4 093c92 093cbe 093d98 093dda 093f4a 094200 0943d2
09450c 0946fc 094854 094a6a 094bd4 094c5e 094c8c 094d0a 094d2c 094d5a 094ebe 094f70
09533c 0953c8 0953e4 095552 095776 095822 0958aa 095914 09599e 0959f2 095a46 095c24
095d1a 095d44 095dd6 095e00 095e5a 095fe6 096036 09662a 096718 096786 0968e8 097350
097bae 097bd0 097ce0 09815c 0981b6 098370 0983b2 0983da 0983e6 098466 098488 0984b0
098536 098564 09861a 0986c2 0986c4 0986f4 09871c 098738 09875c 0987d2 098a20 098b52
098b8a 098bdc 098c3c 098d98 098ece 098f9e 098fae 0991aa 099294 099368 099458 0994ec
099508 099566 0995ce 0995fc 09965c 09968e 099948 099966 099968 0999ec 099a60 09ddc6
09e1e4 09e79a 09e84a 09e9ca 09ece4 09ee28 09eebe 09f03c 09f0c6 09f0f0 09f10e 09f132
09f182 09f192 09f1f2 09f218 0a673a 0a7034 0a7100 0a714e 0a7296 0a72e8 0af576 0af58a
0af5ee 0af6d8 0af900 0af9d6 0afaee 0afb1e 0afc34 0afe2e 0afe5e 0aff68 0b0064 0b00ca
0b027a 0b02f2 0b0526 0b06a8 0b09fe 0b0a76 0b0cb2 0b0e34 0b1e84 0b2806 0b287c 0b28c2
0b2908 0b2a98 0b2aa4 0b2b48 0b2cbe 0b2d60 0b2ddc 0b2e6a 0b30fa 0b3134 0b32a2 0b3342
0b33b4 0b35ce 0b364a 0b3658 0b370a 0b3732 0b3740 0b37e6 0b38f8 0b3994 0b3cb8 0b3cc6
0b3ce0 0b3cee 0b4066 0b4296 0b42bc 0b44ce 0b44f4 0b475a 0b4780 0b495a 0b4fdc 0b505a
0b50a0 0b50be 0b50dc 0b50f8 0b5124 0b519e 0b51c8 0b536e 0b5446 0b5474 0b549e 0b5646
0b5728 0b572a 0b58d2 0b59da 0b59dc 0b5a4e 0b5b74 0b5ce6 0b5d2e 0b5d6a 0b5da0 0b5ea0
0b5f58 0b6048 0b60c6 0b61ae 0b6bc6 0b6e06 0b6e3c 0b6e3e 0b700e 0b7086 0b70c8 0b7154
0b71c8 0b767c 0b76c6 0b77da 0b783a 0b78ca 0b7988 0b7a10 0b7a52 0b7b4a 0b8398 0b885c
0b88c8 0b8924 0b89ae 0b89bc 0b8a3c 0b8a58 0b8d60 0b8d8c 0b8df6 0b8e44 0b928c 0b9400
0b9416 0b9450 0b94bc 0b9526 0b953a 0b958c 0b9660 0b9836 0b9880 0b998e 0b99aa 0b9a06
0ba5a4 0ba5ba
```

### Rally-X original handlers

```text
041640 0416e4 04195e 0419b4 041a5a 041aca 041caa 041cfa 04262e 042652 042eb4 042f7c
043072 0451f8 045298 04530a 0453a8 04553a 045548 0455ec 045646 0456cc 045728 045784
045df0 045ed2 045f44 04614c 046214 046b2c 046b5a 046c60 046f4e 047036 047254 0472ee
0475c0 049488 049526 049560 049594 049984 049b32 049bd2 049c9a 049cfc 049d32 04a8fc
04a906 04c098 04c10a 04c144 04c1f4 04c30a 04c360 04c38c 04ed84 04ee36 04f044 04f270
04f27c 04f288 04f5aa 04f71e 04f854 04f860 04fecc 04ff0a
```

### Rally-X Arrangement handlers

```text
0036dc 0037b2 041640 0416e4 0418dc 04190a 04191e 041948 04195e 041a04 041a5a 041aca
041caa 041cfa 041d76 041dba 041df4 041e6c 041ea4 041ecc 041f04 041f26 041fc4 041fde
042054 042074 0420a0 0420f2 0423ac 04241e 04262e 042652 042908 042934 042e24 042e2c
042eb4 043072 045042 04504c 0451f8 04524c 045298 04530a 0453a8 04547c 0454a2 04553a
045548 0455b6 0455ec 045df0 045ed2 045f44 04614c 046214 046b2c 046b5a 046c60 046f4e
047036 04722a 047254 0472ee 0475c0 049488 049526 049560 049594 049984 049b32 049bd2
049c2a 049d34 049d70 049de6 049e28 049e4a 049e86 04a8fc 04a906 04c098 04c166 04c1f4
04c30a 04c360 04c38c 04c71a 04c860 04cb82 04cb8e 04cb9a 04e154 04e194 04e228 04e328
04e3ba 04e416 04ed84 04ee08 04ee36 04f5aa 04fa5e 04fd1e 04fe82 04feae 04fecc 04ff0a
```

### Dig Dug original handlers

```text
0bae1a 0baf38 0baf8c 0bafbc 0bb36e 0bb3c2 0bb800 0bb994 0bba70 0bbb4c 0bc064 0bc148
0bc198 0bc1ee 0bc244 0bc3be 0bc41e 0bc4a4 0bc4d8 0bc586 0bc7aa 0bc856 0bc858 0bc87c
0bc886 0bc8ea 0bc934 0bc970 0bc9d4 0bcba4 0bcbd8 0bcc68 0bcf6a 0bcfa6 0bcffa 0bd9e0
0bdb94 0be222 0be320 0bebf6 0bec2e 0befd2 0bf708 0bf712 0bf79a 0bf7a8 0bfaf6 0bfb68
0c06fe 0c0770 0c0c6e 0c0d72 0c0da6 0c0e42 0c6f4c 0c6f68 0c6f7c 0c700a 0c718e 0c723a
0c7250 0c72d0 0c7688 0c7ae4 0c7b48 0c7c2e 0c7c7a 0c7e72 0c7e98 0c82c2 0c82e4 0c8bf0
0c8c90 0c8fb4 0c9012 0c9056 0c90fc 0c913c 0c91e2 0c9270 0c94ae 0c94f4 0c9596 0c967e
0c9868 0c98ac 0c991a 0c99a0 0c99e6 0c9a86 0c9ada 0c9b84 0c9bd8 0c9cf2 0c9d0a
```

### Dig Dug Arrangement handlers

```text
0bafbc 0bafcc 0bb044 0bb098 0c87c6 0c87d4 0c9d8c 0c9df0 0c9e8c 0c9ef4 0c9f30 0c9f76
0c9fbe 0ca014 0ca04e 0ca0ee 0ca0fc 0ca29a 0ca380 0ca424 0ca438 0ca486 0ca49c 0ca9f8
0caa7c 0caaec 0caca8 0cad12 0cad2c 0caed6 0caf0c 0cb0d6 0cb28a 0cb2aa 0cb3be 0cb4c8
0cb508 0cb516 0cb5ce 0cb6ae 0cb6d4 0cb75a 0cb770 0cb7a6 0cb7d0 0cb850 0cb8a4 0cb8fc
0cb918 0cb9ee 0cba06 0cba9e 0cbafa 0cbb1a 0cbb46 0cbb8c 0cbbe0 0cbc12 0cbcbc 0cbdac
0cbe9e 0cbebe 0cbed0 0cbf00 0cbf14 0cbf46 0cbf48 0cc6ec 0cc8c2 0cc8d8 0cc904 0cc924
0cc956 0cc9e2 0cc9f8 0cca5c 0cca90 0ccaaa 0ccf34 0ccfbc 0ce2dc 0cefde 0cf052 0cf118
0cf456 0cf484 0cf7aa 0cf7c8 0cf816 0cf844 0cf8b0 0cfa04 0d006c 0d00b2 0d0146 0d0184
0d01de 0d01f4 0dc3ec 0dc420 0dc4a8 0dc506 0dc564 0dd6ba 0dd6fa 0ddebe 0ddefe 0de774
0de7c2 0de7cc 0dedbc 0dedfc 0dee14 0def44 0defb6 0df1fc 0df286 0df4b6 0df54a 0df5c2
0df61e 0df788 0df7e8 0df848 0dff92 0e0202 0e025e 0e088c 0e08ec 0e0dd8 0e0e4c 0e0f9c
0e0fc4 0e114c 0e11ac 0e1872 0e18ce 0e1d7c 0e1db6 0e1ef0 0e1fbc 0e21b6 0e21ec 0e2286
0e22bc 0e233a 0e2394 0e23d4 0e23fe 0e250e 0e2532 0e259e 0e25e0 0e2640 0e2680 0e26e6
0e2728 0e2794 0e27d6 0e287a 0e2c08 0e2c74 0e2ca0 0e2d16 0e2d42 0e2db8 0e2e32 0e31d8
0e3216 0e3870 0e38a0 0e3c16 0e3c56 0e3d28 0e3dac 0e3e4a 0e3e60 0e3e74 0e3ebc 0e3edc
0e3f4c 0e3f4e 0e4020 0e40ae 0e4178 0e41e6 0e4214 0e4604 0e46d0 0e4ae2 0e4b52 0e4b62
0e4e64 0e50ca 0e55b4 0e56ac 0e571e 0e5786 0e578e 0e57a2 0e5842 0e5878 0e58c4 0e597a
0e5988 0e59a0 0e5a3c 0e5a72 0e5a86 0e5c00 0e5c74 0e5dd8 0e5dfc 0e5e68 0e5eba 0e601e
0e602e 0e60b8 0e60ea 0e6c08 0e6cc0 0e6eb4 0e6ed4 0e6f9e 0e6fde 0e70be 0e70ea 0e715c
0e7214 0e726c 0e72a0 0e72d6 0e7318 0e737a 0e73bc 0e7420 0e7460 0e74cc 0e74f6 0e751a
0e75f0 0e762c 0e76be 0e7728 0e779c 0e78e4 0e78f4 0e7914 0e79aa 0e79e0 0e7a02 0e7a10
0e7a48 0e7b04 0e7bc6 0e7bf6 0e7c82 0e7d0e 0e7d9a 0e7e68 0e7f3e 0e7f76 0e7f92 0e8022
0e8060 0e80e0 0e815c 0e86ee 0e8732 0e8912 0e891a 0e89a8 0e89c6 0ed74e 0ed7f8 0ed88a
0ed9a4 0edba4 0edbb2 0edbd0 0ee0e2 0ee0f0 0ee256 0ee296 0ee328 0ee570 0ee594 0ee600
0ee656 0eeaf0 0eeb1e 0eeb42 0eeb9e
```

### System and shell handlers

```text
0026e8 00271a 0036dc 003726 00376c 0037b2 013fd6 014172 014dfa 0255b0 027034 027302
0275dc 027624 027672 0276cc 027726 027780 027928 028d94 028e96 028f0e 028fda 0290de
0294a6 02964e 0296b8 0297d2 0299a6 029a14 029b30 029c18 029d16 029e2a 029f8a 02a018
02a07e 02a0fe 02a192 02a212 02a292 02a312 02d91e 02dab4 02e51c 02e550 02e6f4 02e744
02e79c 02e828 02e86e 02e942 02e976 02ea32 02eeb2 02f5d2 02f6c8 02f6fc 02f780 02f7f0
02ff1e 03001c 0327be 032dce 032e12 032e94
```

## Pac-Man Arrangement validation

**Verified.** The original session ran for 3,600 frames and covered 13,670
instruction PCs. Its 116 oracle-dispatched handlers match the supplied list
after accounting for the seven entries already native in this checkout
(`26e8 271a 13fd6 14172 84d98 8536c 85628`). All 123 supplied entry
addresses appear in the original instruction coverage. Compare those
addresses to the `handlers` field of the two JSON outputs above.

```sh
source .deps/env.sh
NCV2_LIST_HANDLERS=1 NCV2_COVERAGE=/tmp/arrangement.pcs \
  cargo test --locked -p pacman-arrangement --test session -- --nocapture
python3 tools/re/m68k.py cover /tmp/arrangement.pcs 8543e 8d1bc 9090c 93f4a
```

**Verified misses.** The Pac-Man Arrangement game-root scan finds 110 of
the 123 supplied entries. The other 13 are `26e8 271a 3726 13fd6 14172
14dfa 255b0 28d94 28e96 327be 32dce 32e12 32e94`. Each is present
in the separate system and shell scan. `36dc` is in both scans. There
are zero misses in the union.

**Verified extras.** The game-root scan adds 336 addresses beyond the
recorded set. For 330, none of the reported installing PCs executed.
These are static branch candidates beyond the recorded path. This
comparison indicates skipped installation sites. It does not establish
that every state is reachable on the board. The other six are as follows.

| Extra | Coverage and disposition |
|---|---|
| `8546c` | `85464` installed it and fell through to it. The session took the branch at `85474` and killed the task before another dispatch. |
| `8d1bc` | `8d1b4` installed it and fell through. On that path `8d1d0` restored the saved handler before return. |
| `909b4` | `90996` installed it and reached it by branch. The covered path rewrote +28 at `909be` before return. |
| `93f4a` | `93f42` installed it and fell through. Coverage reaches the next +28 write at `941f2`. |
| `a7100`, `a7296` | Both are slots of the round-indexed store at `a6f8e`. The common store PC executed, while neither target PC did. `a7034` is in the dispatch log. |

**Verified grouping.** The following ledger accounts for every game-root
extra. It performs a breadth-first search over call, tail and install
edges starting at `3440e` and the observed game entries. Each line shows
the first extra handler on the shortest discovered path, its installing
PCs, and the extras grouped under it. This is one path attribution per
address. Some have other predecessors. A line with one member records a
directly attributable unobserved install. Compare the installing PCs
against the coverage file for the disposition above. Reproduce the edges
with `handler_closure([0x3440e], "arrangement")` from `tools/re/m68k.py`.

**Verified examples.** `86f4c` calls the launcher for `3e396` when
`406ee4` is zero, for `3e960` when it is one, and takes another route
when it is 22. `85734` gates the `87cd0` allocation on `fp@(182)`.
`88384` can jump to `b6d74`, which installs `b6e3e`.
`97bae` reaches `b3098` through the block at `97ccc`. The paths
explain why code in the `b0000` band appears in the game 0 inventory.
See `flow 85628 86f4c 88384 b6d74 97bae 97ccc b3098` and
`callers 3e378 3e942 --from 86f4c`.

```text
first   store PC(s)                 group members
3e960 3e950 3e960 3eaa8 3edc2 3f040 3f0ae 3f11c 3f18a 3f49c 3f51c 3f59c 3f5fa 3f63e 3f8c6 3f94c
4055c 40552 4055c 40cfc 40da0 41178 41302 b6bc6
8426a 84262 8426a
8546c 85464 8546c
87cd0 85746 87cd0
87d18 8752c 87d18
87d42 9e882 87d42 87d80
893f6 893ee 893f6
8940e 89406 8940e
89536 894a8 89536
89858 89850,b028e,b0306,b053a,b06bc,b0a12,b0a8a,b0cc6,b0e48 89858
8c63c 8c624 8c63c 8c64a
8c7be 8c7b6 8c7be
8c9c6 8c90e 8c9c6
8ca06 8c8d6 8ca06
8cac8 8c360,8c3e6,8c488,8c508,a68fc,a697c,a69fe,a6ada,a6b5a,a6bf8,a6c78,a6cfa,b24ae,b2530,b87d2 8cac8
8cb12 89988 8cb12
8cbf6 8cbc6 8cbf6
8d1bc 8d1b4 8d1bc
8d3bc 8d3b0 8d3bc
8d4ea 8d416 8d4ea
8d604 8d5f2 8d604
8d6ee 8d42c 8d6ee 8d796 8d7a4
8da06 8d9f2 8da06
8da66 8da5e 8da66
8dc20 8dc18 8dc20
8dc76 8dc68 8dc76
8dcd8 8db2c 8dcd8 8dd02
8de4a 8ddc0 8de4a
8de74 8dde0 8de74 8defc
8e040 8e038 8e040
8e1d4 8e1a8 8e1d4
8e23c 8e13c 8e23c 8e314
8e276 8e0be 8e276
8e3e8 8e3d8 8e3e8
8e568 8e4e2,b84ba,b8ace 8e568
8ede2 8eba4 8ede2 8f26a 8f2e6 8f346 8f3b2 8f3f0 8f420 8f57e 8f5b6 8f5d6 8f636 8f73c 8f864 8f894 8f8e0 8f908 8f95a 8f968 8f9ec 8fa92 8faa0 8fab6 8fac4 8fae8 8fb22 8fb56 8fb86 8fbaa 8fbb8 8fbdc 8fc16 8fc5c 8fc8a 8fcae 8fcbc 8fcee 8fd1e 8fd52 8fd76 8fd84 8fda8 8fde2 8fe16 8fe46 8fe6a 8fe78 8fe9c 8fed6 8ff1c 8ff4a 8ff6e 8ff7c 8ffae 8ffde 90012
906aa 90696 906aa
909b4 90996,b9876 909b4
909e6 97a20,97a56 909e6
91b90 91622 91b90
91cec 914ca 91cec
91e88 919a8 91e88
9200c 91a1e 9200c
9341e 933b6 9341e
93538 93432 93538
9356c 93562 9356c 93592
93cbe 9472e,94da4 93cbe
93d98 8cc84,934d0,b2c26,b973e 93d98
93f4a 93f42 93f4a
943d2 942f6 943d2 9450c
946fc 9430a 946fc 94854
94ebe 94eae 94ebe
958aa 958a2 958aa
95914 95816,9590c 95914
9599e 9597e 9599e
95a46 90d24,95f54 95a46
95c24 95b1a,95b7a,95bb8,95bf6 95c24
95d1a 91544 95d1a 95d44
95dd6 91b64 95dd6 95e00
95e5a 90302 95e5a
97bae 97b9e 86ea0 97bae 97bd0 97ce0 983da 9871c 98738 9875c 987d2 98a20 98b52 98b8a 98bdc 98c3c 98d98 98ece 98f9e 98fae 991aa 99294 99368 99458 994ec 99508 99566 995ce 995fc 9965c 9968e 99948 99966 99968 999ec 99a60 b30fa b3134 b32a2 b3342 b33b4 b35ce b364a b3658 b370a b3732 b3740 b37e6 b38f8 b3994 b3cb8 b3cc6 b3ce0 b3cee b4066 b4296 b42bc b44ce b44f4 b475a b4780 b495a b4fdc b505a b50a0 b50be b50dc b50f8 b5124 b519e b51c8 b536e b5446 b5474 b549e b5646 b5728 b572a b58d2 b59da b59dc b5a4e b5b74 b5ce6 b5d2e b5d6a b5da0 b5ea0 b5f58 b6048 b60c6 b61ae
9815c 97ac4 9815c 981b6 98370 983b2 983e6 98466 98488 984b0 98536 98564
9f182 9e632 9f182 9f192 9f1f2
9f218 9e45a,9e4d0,9e546,9e5bc 9f218
a7100 a6f8e a7100 a714e
a7296 a6f8e a7296 a72e8
af576 9e2ba,9e35c af576 af58a af5ee af6d8 af900 af9d6 afaee afb1e afc34 afe2e afe5e aff68 b0064
b00ca af764,af96c b00ca b027a b02f2 b0526 b06a8 b09fe b0a76 b0cb2 b0e34
b1e84 b1d62 95fe6 96036 9662a 96718 b1e84 b2806 b287c b28c2 b2908 b2a98 b2aa4 b2b48 b2cbe b2d60 b2ddc b2e6a
b6e06 b6dfe b6e06
b6e3e b6d94 b6e3c b6e3e b700e b7086 b70c8 b7154 b71c8 b767c b76c6 b77da b783a b78ca b7988 b7a10 b7a52 b7b4a b8398 b885c b88c8 b8924 b89ae b89bc b8a3c b8a58 b8d60 b8d8c b8df6 b8e44 b928c b9400 b9450 b94bc b9526 b953a b958c b9660 b9836 ba5a4 ba5ba
b9880 925c2 b9416 b9880 b998e b99aa b9a06
```

**Verified shell extras.** The shell/bootstrap inventory contains 52
addresses beyond the trace and beyond the game-root inventory. They are
the system and shell list above after subtracting the 13 shell-only hits
and the common hit `36dc`. None of their recorded install PCs appears
in the session coverage. The session takes only selected sequencer
branches. For example, `255b0` can also call `272ea`, `290c6`,
`29e12` and `2d900`; these seed other shell task families. Check
`flow 255b0` and `handlers 26c0 --shell-only --json`.

## Ownership and spawners of the low-address trace handlers

**Verified.** The system initial-state handler `26c0` calls the
sequencer creator `25594` and the creators for shadow, sprite and coin
tasks. It installs `26e8` on itself at `26e0`. `2702` installs
`271a` at `2710`, `13fbe` installs `13fd6` at `13fcc`, and
`1410c` installs `14172` at `1411a`. These run at board scope
across all six variants. See `flow 26b6 26c0 2702 13fbe 1410c` and
`rg -n '26e8|271a|13fd6|14172' crates/ncv2-core/src/system/`.

**Verified caller and install sites.** The middle column gives the
creator and its caller PC or the handler that performs the assignment.
The shell paths are available to the collection across games and modes.
Individual features depend on the sequencer state. The game-root
memberships in the last column come from the six isolated inventories.

| Handler | Installer and incoming call evidence | Membership |
|---|---|---|
| `36dc` | `3624` at `3638`. Shell callers include `27bba` and `32b2a`. Pac-Man Arrangement callers include `3e1b8` in `3e1ac`. Rally-X Arrangement calls at `4eda4`, `4edc6`, `4edd6` in `4ed84`. | Shell, Pac-Man original and Arrangement, Rally-X Arrangement |
| `3726` | `3652` at `3666`. Shell callers include `327be` at `32a02` (covered) and `2a474` at `2a480`. Pac-Man original calls it at `3d6c2`. | Shell, Pac-Man original |
| `14dfa` | `14de2` at `14df0`, called by `255b0` at `25b40`. The task writes EEPROM via `196e0`. | Shell |
| `255b0` | `25594` at `255a2`, called by `26c0` at `26d2`. | Shell |
| `28d94` | `28d6e` at `28d82`. Callers at `2747a 291b0 2db9e 2eb16 2f19c 328ba`; `328ba` is in `327be` and covered. | Shell |
| `28e96` | `28d94` at `28dd2`. | Shell |
| `327be` | `327a6` at `327b4`, called by `255b0` at `259b8` and `259e2`. | Shell |
| `32dce` | `327be` at `328b0`. | Shell |
| `32e12` | `32dce` at `32df2`. | Shell |
| `32e94` | `32e72` at `32e82`, called by `327be` at `328c0`. | Shell |

Run `callers 14de2 327a6 28d6e 32e72 3652 --from 255b0 327be 32dce`,
`callers 3624 --from 3e1ac 4ed84`, and
`flow 3624 3652 14de2 14dfa 25594 28d6e 28d94 327a6 327be 32dce 32e72`.
The JSON closure recovers additional shell parents beyond these callers.
The two tasks at `36dc` and `3726` step a palette factor in opposite
directions and both call `3590` (verified with `flow 36dc 3726 3590`).

**Verified Pac-Man Arrangement family.** All entries below install via
`3350`. The family is exclusive to Pac-Man Arrangement in the six
game-root censuses and is absent from the isolated shell census.
Its game path starts at `86f4c` → `87004` → `3e378`.

| Handler | Creator and install PC | Caller when distinct |
|---|---|---|
| `3dfda` | Shared block at `3df46` | `3e396` and the alternate state `3e960` branch into the block. |
| `3e396` | `3e378` at `3e386` | `87004` in the continuation from `86e76` |
| `3e49c` | `3e396` at `3e47c` | |
| `3e538` | `3e396` at `3e40e` | |
| `3e670` | `3e396` at `3e424` | |
| `3e6d4` | `3e396` at `3e43a` | |
| `3e738` | `3e396` at `3e450` | |
| `3e79c` | `3e396` at `3e466` | |
| `3f6c8` | `3f6ac` at `3f6ba` | `3e49c` at `3e4e0`, `3e538` at `3e588`, and `3e670/3e6d4/3e738/3e79c` at `3e6c4 3e728 3e78c 3e7f0`; alternate scene at `3eb0a 3ee24 3f0a4 3f112 3f180 3f1e8 3f314`. |
| `3f74a` | `3f72e` at `3f73c` | `3e91c`, and `3f3ae` in the alternate scene |
| `3f7ca` | `3f798` at `3f7a6` | `3e5ca 3e8fe`, and `3ef3c 3f38c` in the alternate scene |
| `3f84c` | `3f7ca` at `3f804` | |
| `3fb8a` | `3fb6e` at `3fb7c` | `3e396` at `3e488`, `3e960` at `3ea94` |
| `3fc46` | `3fc2e` at `3fc3c` | `3e396` at `3e48c`, `3e960` at `3ea98` |
| `3fc8e` | `3fc46` at `3fc76` | |

Run `callers 3e378 --from 86f4c`,
`callers 3fb6e 3fc2e --from 3e396 3e960`,
`callers 3f6ac 3f72e 3f798 --from 3e49c 3e538 3e670 3e6d4 3e738 3e79c 3eaa8 3edc2 3f040 3f0ae 3f11c 3f18a`,
and `flow 3e378 3e396 3e960 3f6ac 3f72e 3f798 3f7ca 3fb6e 3fc2e 3fc46`.
Scene roles are inferred from the mode checks and the spawned objects.

## Shared code

### Same-address entries

**Verified.** Intersect the `routines_list` sets of the three Arrangement
JSON reports, retaining entries present in two or more. All 57 are in
`[0, 0x20000)`. The corresponding high-region intersection is empty,
including all three pairwise intersections. The shell is outside this
comparison.

| Arrangement game roots | Shared entries below `0x20000` |
|---|---|
| All three (42) | `2000 2b52 2dec 3350 344c 3452 34a2 3504 146b4 146f4 14722 14756 14c8e 14d58 14db8 17894 17a30 18c6c 18cb0 18d0e 18d28 18e58 18e80 18f88 18f9a 18fd0 190cc 19376 1941e 19688 196cc 196e0 19700 19730 19764 198be 198d4 198dc 198f0 19906 19cae 19cd2` |
| Pac-Man and Rally-X (8) | `3590 35ea 3624 36dc 139fc 13a18 13cde 14664` |
| Pac-Man and Dig Dug (6) | `2bee 2c50 2d42 13f50 14cd8 14d22` |
| Rally-X and Dig Dug (1) | `2b66` |

**Verified source status.** Address matches in the Rust system directory were
checked against their function bodies. A CRC span or an end address
alone does not establish a native implementation.

| Addresses | Rust status |
|---|---|
| `2b52 3350 344c 3452 34a2` | Native task/random implementations in `system/tasks.rs`. |
| `14664` | Native sound reset in `system/credits.rs`. |
| `19700 19cae` | Native EEPROM byte writer and statistics save in `system/stats.rs`. |
| `196e0` | Its two byte writes use the operation implemented at `19700`. The address appears in the stats documentation and ROM verification. No standalone word-writer entry was found. |
| `146b4 146f4` | Native request/stop in `ncv2-core/src/sound.rs`, outside `system/`. |
| Remaining shared entries | No corresponding native entry found in `system/`. This includes the board service flow starting at `17894` and the palette fade pair's helper at `3590`. |

```sh
source .deps/env.sh
rg -n '0x(2b52|3350|344c|3452|34a2|14664|196e0|19700|19cae|146b4|146f4|14722|2b66)' \
  crates/ncv2-core/src/system/ crates/ncv2-core/src/sound.rs
python3 tools/re/m68k.py flow 14664 146b4 146f4 14722 196e0 19700 19cae
```

### Relocated and near-duplicate routines

**Verified comparison.** Compare entries exclusive to one side of each
of the 15 variant pairs. Load the routine maps from `handler_closure`;
sort the instructions by address. Restrict entries to each variant's
local code regions. Intra-routine addresses become instruction ordinals.
Other absolute ROM operands within the local regions become a common
token. Address-like decimal immediates in long MOVE or CMP use the
same rule. For reference, these are the comparison regions (half-open):

| Variant | Local regions |
|---|---|
| Pac-Man original | `3440e–3dfa0` |
| Pac-Man Arrangement | `3440e–41640`, `83f00–badce` |
| Rally-X, both | `41640–54000` |
| Dig Dug original | `badce–cbb78` |
| Dig Dug Arrangement | `badce–f0000` |

One pair meets 0.90 instruction-sequence similarity with at least 12
instructions on both sides under the ROM-only normalization. Dig Dug
`baf38 → bb044` matches at 1.000 with 17 instructions on each side.
The routines call the same setup and allocation helpers and install
different handlers. In a second pass, repeated game-RAM addresses in
`406800–40a000` become first-use ordinals. Local ROM references collapse
to a common token. Numeric immediates and register-relative displacements
become operand-kind markers. Opcodes, operand registers, unaffected
absolute operands and instruction order remain in the fingerprint.
Use `difflib.SequenceMatcher(..., autojunk=False).ratio()` on the resulting
instruction tokens. Require at least eight instructions per routine and a
score of at least 0.80. The size counts below are 68000 instructions.
The score measures structural similarity. Copy ancestry and interchangeable
behavior are inferred.

| Variants | Routine pair | Sizes | Score |
|---|---|---:|---:|
| Pac-Man original → Arrangement | `3d976 → 40d74` | 9 / 10 | 0.842 |
| Pac-Man original → Rally-X Arrangement | `3d8f2 → 418dc` | 8 / 8 | 0.875 |
| Dig Dug original → Arrangement | `baf38 → bb044` | 17 / 17 | 1.000 |
| Dig Dug original → Arrangement | `baf8c → bb098` | 10 / 9 | 0.947 |
| Dig Dug original → Arrangement | `be920 → cd9ce` | 39 / 51 | 0.867 |
| Dig Dug original → Arrangement | `beb48 → cdc24` | 26 / 20 | 0.870 |
| Dig Dug original → Arrangement | `bf610 → ce35e` | 17 / 16 | 0.848 |
| Dig Dug original → Arrangement | `bf654 → ce3a2` | 27 / 28 | 0.800 |
| Dig Dug original → Arrangement | `bf654 → ce400` | 27 / 28 | 0.800 |
| Dig Dug original → Arrangement | `bf6ae → ce3a2` | 27 / 28 | 0.800 |
| Dig Dug original → Arrangement | `bf6ae → ce400` | 27 / 28 | 0.800 |
| Dig Dug original → Arrangement | `c0d2a → e01ba` | 20 / 20 | 0.900 |

Verify sizes and inspect the candidates with
`flow 3d976 40d74 3d8f2 418dc baf38 bb044 baf8c bb098 be920 cd9ce beb48 cdc24 bf610 ce35e bf654 bf6ae ce3a2 ce400 c0d2a e01ba`.
The Pac-Man pair is a similar spawn initializer with different locals.
The Pac-Man/Rally-X pair is a short sequence of object field writes
with different destinations and values. It is weak evidence for reuse.
The Dig Dug candidates share more specialized state and control flow.
For example, `bf610` and `ce35e` both call `beb9c` before computing
two adjusted coordinates and dispatching through a signed-offset table.
The four tied Dig Dug pairs identify two families of related leaves.
Zero pairs between the three Arrangements meet the structural cutoff. Short idioms and routines with substantially
reordered control flow are outside this comparison.

## Crate recommendation

**Inferred.** Keep the board contract in `ncv2-core`. Reuse its scheduler,
task blocks, register residue, sprites, video state, credit and statistics
services, sound mailbox and ROM reader. A shared Arrangement crate should
be small. Put verified reusable palette fades, graphics setup helpers and
shell-to-game launch contracts there if their interfaces sit above the
board layer. The low-address helpers are candidates to test against callers
from multiple games before exposing them. The unused-on-this-trace service
and reset paths merit separate tests and ownership as board services.

**Inferred.** Give collection sequencing, selection screens and shell
tasks their own module or crate, so a standalone Arrangement can boot
through a direct launcher while a collection build uses the sequencer.
Keep board-wide tasks at board scope. Keep Pac-Man's `3e396` scene
family, the `8xxxx–bxxxx` Pac-Man task logic, the shared Rally-X
state machine and its mode-specific branches, and both Dig Dug task
families with their respective games. The Dig Dug clone candidates are
evidence for reuse inside its game package. Bring any such helpers
together only after verifying the original and Arrangement callers with
the oracle.

**Open.** Capture Rally-X and Dig Dug sessions to validate their static
inventories and mode-specific branch candidates. Extend the Pac-Man
captures across the unused launch modes, rounds and failure paths. Verify
the targets of unexercised RAM handler restores and the board-service
resume path before treating the inventories as exhaustive.
