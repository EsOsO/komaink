# AI upscaling

The optional `upscale-ai` pipeline step runs ONNX inference locally on the
CPU. It is disabled by default. Enable it with `--step upscale-ai` or add it
to a configured pipeline before `resize`.

The step only processes pages whose dimensions are smaller than the selected
profile's screen resolution. It uses tiled inference for large pages and
leaves final sizing to the `resize` step.

## Models

| Model | Scale | Intended use |
|---|---:|---|
| `realesrgan-anime` (default) | 4× | Anime and manga artwork |
| `realesrgan-general` | 4× | General images |

Select a model from the CLI:

```sh
komaink preview volume.cbz -o preview.png -p kobo-sage \
  --step upscale-ai:model=realesrgan-anime
```

Each model is downloaded on first inference when needed, not during pipeline
validation or `--dry-run`. Downloads use HTTPS URLs pinned to immutable
revisions, and KomaInk checks the expected file size and SHA-256 before
installing the model in the per-user cache. A network connection is needed
only for the first use of each model. Model files are not bundled with KomaInk.

The models are hosted on Hugging Face: [Real-ESRGAN anime](https://huggingface.co/RekluzLabs/realesrgan_anime6b.onnx)
and [Real-ESRGAN general](https://huggingface.co/Heliosoph/realesrgan-onnx).
The model cards identify BSD-3-Clause licensing; consult them for full terms.
