Replay the deterministic cold-boot wandering input scripts from the repository
root (requires `NCV2_ROM_PATH`). Use a fresh EEPROM path for each attempt:

```sh
export NCV2_ROM_PATH=/path/to/ncv2.zip
replay_dir=$(mktemp -d)
cargo run --release -p pacman-arrangement --bin pacman-arrangement -- \
  --headless 7200 --inputs crates/pacman-arrangement/tests/inputs/native-1p.txt \
  --eeprom "$replay_dir/1p.eeprom"
cargo run --release -p pacman-arrangement --bin pacman-arrangement -- \
  --headless 7200 --inputs crates/pacman-arrangement/tests/inputs/native-2p.txt \
  --eeprom "$replay_dir/2p.eeprom"
```

The first script inserts one slot-2 coin and presses P1 Start at frame 300;
the second inserts two coins and presses P2 Start at frame 300, then P1 Start at
301 to join the other player (standalone boot uses independent joining). Both change
direction every twenty frames from frame 800. No later Start presses are
sent, allowing game over to return to attract.

Run the ignored native state check (asserts accepted player starts and game-over
exit for both scripts):

```sh
cargo test --release -p pacman-arrangement --test native_replays -- --ignored --nocapture
```

After the game root retires, the standalone host invokes native launcher
`0x855e4` again, returning to Arrangement's title/instructions attract flow.
This host policy replaces the collection shell's selection flow; original
game and board task handlers retain their oracle-verified exit behavior.
