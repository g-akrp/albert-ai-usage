# Approved Windows tray raster fixtures

These three files contain 16×16 top-down BGRA pixels (1024 bytes each), extracted directly from the user-approved `windows/target/tray-icon-tight.png`, not from the Rust renderer. Transparent pixels are zero BGRA. The ignored preview and generator remain unchanged.

Extraction: sample the tight 5× tiles at `(252 + 5*x, 161 + 102*i + 5*y)` for `i=0,1,2`, replacing background RGB `(18,22,28)` with transparent black. The tiles are CDX/7%, CDX/47%, and CLD/FULL. Their 1× and light-background counterparts must agree after background removal.

| Evidence | SHA-256 |
| --- | --- |
| `windows/target/tray-icon-tight.png` | `5c31f8c7358eba047bb08243daec335990261054225827c1bd4160f71aaf87cd` |
| `windows/target/tray_gen/compose-tight.ps1` | `73ee582996c85abf3944f7b032f5109106e5397ab16770b1ba39f807fa601440` |
| `windows/target/tray_gen/compose-equal-edge.ps1` (inherited FULL and colors) | `b528d8cc0eb3858ea1ca2666fae644c690b131226f93dd84b4e26bb3fb242507` |
| `cdx-7.bgra` | `bdaa6364cbbb495ccfce04ba9d529b4f73f21c1e850cae598ff0e8fc772b9691` |
| `cdx-47.bgra` | `02816eef96ced3cfc31f967b1ebc8a8dbf731bfd47bb4cacb18fa76a34580650` |
| `cld-full.bgra` | `843ea4b963c5ea78570dd988c96567b7eaddd492a974aa06272a7da182603b8f` |

The generator defines equal logical slots at 0, 16/3, 32/3, 16. Integer ink occupies x=0..4, 6..9, 11..15; glyph rows may contain optical notches. The upper band occupies y=0..7, y=8 is transparent, and the lower band occupies y=9..15. FULL is a single 16-pixel band. Larger rasters use nearest-neighbor sampling of this exact 16×16 source.
