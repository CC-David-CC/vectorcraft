# Mirror a simple SVG in WebOS with browser QCodex 0.179

**21 December 2026 · Available on [ksu.codes](https://ksu.codes/).** Browser QCodex offers one VectorCraft operation, `mcp__vectorcraft__flip_copy`. It opens a separate project and saves a reflected SVG. Use the editor directly for general vector editing.

## What persisted in Files

On viewer `7780806335e7`, ARM64 QCodex 0.179.0 and Qwen4 on R730 made a new 160 × 100 SVG from a four-rectangle drawing. A fresh browser downloaded both files and reopened the copy. All four shapes, colors and 16,000 cells matched the expected reflection. The source was byte-identical.

The signed turn took 113 seconds and settled at 7,730 CC for three requests. The independent reopen made no model request. The same tool is available on viewer `68b3a3382c01`. The name of the app distinguishes it from PhotoCraft’s PNG operation.

## Try it in the editor

Use a 160 × 100 artboard filled by solid rectangles. A 40-pixel stripe along the left edge makes the result easy to check.

1. Choose **Open SVG from device** in VectorCraft. A separate project opens. Select all the artwork with **Ctrl+A**.
2. Open **Window → Transform** and choose **Flip Horizontal**. The selection spans the artboard in this example. Check that the stripe moved to the right edge. **Ctrl+Z** undoes the flip and **Ctrl+Shift+Z** restores it.
3. Choose **File → Export → Export As SVG…**. On a narrow English menu choose **Export SVG…**. Reopen the exported file with **Open SVG from device** and check the artboard dimensions, colors and stripe. Use **File → Save As…** to keep an editable `.vectorcraft` project.

The Transform panel flips the selection. For artwork with unequal margins, check the result carefully. The browser copy tool reflects across the entire artboard, including blank space.

## Try a separate copy with QCodex

Put the original in the Pictures folder in Files. Start with no linked editor and name the source and new output in one request.

> Flip /workspace/Pictures/Flag.svg horizontally and save as Mirror.svg.

The sole MCP pair is namespace `mcp__vectorcraft` and function `flip_copy`, also written `mcp__vectorcraft__flip_copy`. The `file` argument is a full path on the virtual Files drive. The `output` argument is an unused SVG filename in the same folder. The operation opens its own drawing. Undo there affects the draft. Check Files before repeating an interrupted save.

[Files validates the drawing](https://github.com/CC-David-CC/files/blob/949fccf1db467be8519aab0851c623207bee9e4d/src/vector-artwork.mjs) and rebuilds its geometry. Use one integer-sized artboard, 1–128 solid rectangles with integer coordinates and six-digit hex fills, and at most 256 KiB. The maximum is 4,096 pixels per side and 4,194,304 pixels overall. A zero-origin `viewBox` can supply both dimensions. Curves, text, gradients and arbitrary transforms fall outside this tool. For other artwork try **File → Place…** in the editor.

## Package and verify

The [WebOS wrapper](https://github.com/CC-David-CC/WebOS/blob/12f69a08059add02c2d55c896c86af15d8858b2f/assembly/viewer/vectorcraft-app.mjs) selects WebGL. Build VectorCraft `8031393b` with Rust, the `wasm32-unknown-unknown` target, Trunk and [packaging/web/package.sh](../packaging/web/package.sh). Pass a verified site to the viewer with `--vectorcraft-site`. Keep Desktop, [Files copy checks](https://github.com/CC-David-CC/files/blob/949fccf1db467be8519aab0851c623207bee9e4d/src/photo-copy.mjs) and the [shared QCodex adapter](https://github.com/CC-David-CC/webos-qcodex/blob/1e02122944d0be52568eac90230e95078f833d7c6c116ea99db30b36ea5e180b/photocraft-mcp.mjs) together. The adapter also serves PhotoCraft under a separate namespace.

[Isolated Chromium tests](https://github.com/CC-David-CC/WebOS/blob/12f69a08059add02c2d55c896c86af15d8858b2f/docs/browser-qcodex-179-review.md#vectorcraft-horizontal-svg-copies) used SwiftShader software rendering at 1360 px and 390 px with touch emulation. Manual and scripted exports agreed on the 160 × 100 drawing. Reopening verified the colors and geometry, and the source stayed intact. A second drawing tested the margins. Files refused an occupied name.

The development build exceeded the viewer size limit. An [optimized rehearsal](https://github.com/CC-David-CC/WebOS/blob/12f69a08059add02c2d55c896c86af15d8858b2f/docs/browser-qcodex-179-review.md#vectorcraft-packaging-follow-up) fit under 128 MiB after a separate Binaryen 133 step with explicit module features. The signed package used an optimized Rust build and Binaryen 133 with explicit target features. Its 108,881,364 bytes of packaged assets fit the limit. Check the size when rebuilding. A physical phone and unrestricted SVG editing remain outside the tested scope.
