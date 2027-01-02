# tinyasr in winshell

Speech recognition engine by [dkaraush](https://github.com/dkaraush/tinyasr), under the Apache License 2.0 ([LICENSE](LICENSE)). Copied here because it isn't on crates.io, and changed:

- `src/gpu/`: the encoder on Intel integrated graphics. `cl.rs` loads OpenCL at run time, `zip.cl` has the kernels and `zip.rs` drives them. Zipformer2 models only; the others keep running on the processor. Same weights and same arithmetic: int4 with activations quantized to int8 on the fly, multiplied with DP4A.
- `src/kernels.rs`: on x86-64 with AVX2, the last matrix of the beam search is multiplied in 16-bit integers instead of floats, about twice as fast.
- `src/file.rs`: `Transcription::previa`, the text of the part still open, to show while someone is speaking, and `fim_da_pessoa`, which skips the pass that chooses between a full stop and an ellipsis at the end.
- `src/file.rs`, `src/gpu/zip.rs`: the room reserved on the graphics card comes from `LONGEST`, the longest stretch a transcription can send. With a fixed 1280 rows, about 25 s of speech without a full stop didn't fit, and the card was taken for broken.
- `src/model.rs`, `src/lib.rs`: `Models::usar_placa` and `falha_da_placa`.
- Tests: `quantf_matches_f32` allows the error of the 16-bit path (half a step per activation times its weight), which the original tolerance didn't.
- The C interface, the `no_std` runtime and the WebAssembly demo were left out.

The models aren't here: winshell downloads them from [Hugging Face](https://huggingface.co/TelegramMessenger/TinyASR) (also Apache 2.0) when you turn voice typing on.
