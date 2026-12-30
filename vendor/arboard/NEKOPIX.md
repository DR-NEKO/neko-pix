# NekoPix Linux clipboard changes

The base is the arboard 3.7.0 crate. Its MIT and Apache 2.0 licenses are included here. Cargo uses this copy through the root manifest's patch section.

- `src/platform/linux/mod.rs` checks RGBA lengths and uses a fixed PNG Sub filter with fast compression. The image stays lossless. The clipboard payload can grow on some inputs.
- `src/platform/linux/x11.rs` supports sending clipboard data over ICCCM INCR when the payload exceeds a single negotiated X request. The sender advances on property deletion and ends with an empty property. At most eight transfers may run at once. Unresponsive transfers expire after four seconds without progress. A weak reference prevents a stalled client from retaining a replaced clipboard image.
- `tests/scenarios/clipboard-out.sh` in the application repo exercises oversized RGBA, stalled readers, concurrent external readers, re-pinning and replacement. `clipboard-formats.sh` covers incoming formats.

Before upgrading, check upstream for equivalent support and run both tests on an isolated X11 display.
