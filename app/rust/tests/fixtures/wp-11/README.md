# WP-11 whitelist fixtures

All identifiers are fabricated. The USB vendor/product-shaped strings contain no captured device serial or instance ID.

- `csharp-whitelist.json`: exact output of the unchanged legacy `DeviceDetailConverter` for the fabricated Rust fixture, apart from JSON line endings/trailing newline. Includes HTML-sensitive escapes, an umlaut, a surrogate pair, joined hardware IDs, and an empty ID.
- `rust-whitelist.json`: the `serde_json` pretty output asserted by the Rust test, apart from the final fixture newline. The written file uses CRLF; the test normalizes the fixture's own line endings, which follow Git's autocrlf setting. The field order is Name, Description, HardwareId, Class.

The legacy fixture records the on-disk whitelist format. Rust tests retain compatibility with whitelists saved by installed legacy clients; regenerating the oracle requires a separate historical checkout.

Run from `app/rust`:

```powershell
cargo test --locked --lib clean::
```

The ignored `wp11_read_only_scan` test prints real device data. Its output belongs only in the private `D:/GIT/HWID-Privacy/app/rust/golden/wp-11/` folder, never here.
