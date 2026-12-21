# Viewport camera clipping and scale recovery

Date: 2026-11-07

The viewport camera now exposes session-local automatic or manual clipping in
the View controls. Automatic planes follow orbit distance and remain finite
from `1e-9` through `1e15` metres. Manual Near/Far edits validate ordering and
depth precision (`1.01 <= Far / Near <= 1,000,000`) and reject invalid edits
without replacing the previous pair.

Picking uses the same bounded ray segment as the projection, so geometry
outside the active clipping range cannot be selected. Frame Selected and Frame
All restore automatic clipping and reject non-finite or unrepresentable scene
bounds without changing the existing camera. Wheel zoom is finite and bounded
from `1e-6` through `1e12` metres, with a precision floor derived from the
camera target for very large coordinate systems.

Evidence:

- `crates/ezee-app/src/viewport.rs`
- `crates/ezee-app/src/viewport_clipping_tests.rs` (six focused tests)
- `crates/ezee-app/src/interaction.rs` and the View controls in `main.rs`
- `docs/VIEWPORT_INTERACTION.md`

Validation with Rust 1.88, `-j 1`, locked and offline passes **6/6**:

```text
cargo test -p ezee-app --bin ezee-app --locked --offline -j 1 \
  viewport::clipping_tests -- --nocapture
```

Formatting, `cargo check -p ezee-app --bin ezee-app`, and strict Clippy for the
app target also pass. The broader workspace test remains a separate host-level
validation gate.
