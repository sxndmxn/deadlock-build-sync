# Test fixtures

`keyvalues3-v5.kv3.b64` is the base64-encoded
[`v5.kv3.bin`](https://github.com/kristiker/keyvalues3/blob/main/tests/documents/binary/v5.kv3.bin)
fixture from the MIT-licensed `keyvalues3` project. It exercises the same KV3 v5
decoder used for current Deadlock caches without including personal Steam data.

Run `cargo test --package deadlock-build-sync --test safety` to check the fixture and temporary Steam caches.
The safety tests check cache preservation, repeated installation, write guards, backup validation, restoration, and interrupted artifact installation.
These checks do not certify live builds.

`imbue-catalog.json` contains synthetic hero and item identifiers.
It includes MAIN CORE and situational imbue targets, plus an item without a target.
The safety tests check catalog validation, JSON serialization, and the native Steam fields.
They also check ability focus, conflicting targets, reload exclusion, upgrade order separation, and title character limits.

`imbue-steam-build.pb.b64` records the encoded Steam build for the same catalog.
The reference includes item 10 with ability 101, item 16 without a target, and item 17 with ability 102.
The safety tests compare the complete encoded message with the reference.
Run the isolated imbue check with `cargo test --package deadlock-analysis --test imbues`.
This check verifies purchase filters, hero separation, evidence thresholds, and current asset restrictions.
