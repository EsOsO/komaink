# Architecture

KomaInk is a Cargo workspace:

- `crates/komaink-core`: all the logic, as a library with no terminal I/O
  (progress is reported through callbacks), so a TUI/GUI can reuse it.
- `crates/komaink-cli`: the `komaink` binary: argument parsing (clap),
  configuration files, option resolution, progress bars, dry-run, report.

## Flow

```
CLI: Config::load (user config, --config) ─► resolve_options
       profile (+ --width/--height) ─► pipeline (config > profile > derived)
       ─► --pipeline/--step/--set/--no-step ─► Pipeline::build (validation)
     discover (inputs) ─► plan_volume for every volume
       volume_info: ComicInfo.xml ◄ file-name inference ◄ CLI overrides
       output path (mirrored folders or naming template), fingerprint, up-to-date?
     output_collisions ─► abort if two volumes share an output
     --dry-run: print plan and stop

core: convert_volume
       load pages + ComicInfo
       resolve reading direction
       pages in parallel (rayon):
           decode ─► Pipeline::run (steps) ─► encode
       renumber pages, update ComicInfo
       write CBZ atomically (fingerprint in archive comment)
       optional KOReader sidecar
```

## Modules (`komaink-core`)

| Module | Responsibility |
|---|---|
| `profile` | `Profile`, built-in presets, user definitions with `inherits`, derived default pipeline |
| `pipeline` | `Step` trait, `StepSpec`/`PipelineSpec` (TOML), CLI overrides, `Params` validation, `Pipeline` executor |
| `steps` | Built-in steps and the registry (`build_step`, `step_infos`) |
| `page` | `Page`, `PageContext`, reading direction |
| `archive` | Reading CBZ/folders (natural order), source fingerprint, writing CBZ |
| `discover` | Finding volumes in input paths |
| `encode` | PNG (4-bit gray when possible) / JPEG |
| `metadata` | ComicInfo.xml model and overrides, reading direction, naming templates (`render_name`) |
| `metadata::filename` | Series/volume/number/year inference from file names |
| `metadata::koreader` | KOReader sidecar (`<book>.sdr/metadata.cbz.lua`) |
| `job` | Planning, output collisions, caching, conversion, preview, progress events, reports |

## Adding a step

1. Create `crates/komaink-core/src/steps/<name>.rs` with:
   - `pub const INFO: StepInfo` (name, summary, documented parameters),
   - `pub fn build(p: &mut Params) -> Result<Box<dyn Step>>` reading every
     parameter through `Params` (unknown keys are rejected automatically),
   - a struct implementing `Step::apply(page, ctx) -> Result<Vec<Page>>`.
2. Register it in the `REGISTRY` array in `steps/mod.rs`.
3. It is now usable from TOML (`[[pipeline.step]] name = "<name>"`), from
   `--step`, and listed by `komaink steps list` / `steps show`.

## Phase 2: AI upscaling

Planned as an additional step (e.g. `upscale-ai`) implementing the same
`Step` trait, either by invoking an external binary such as
`realesrgan-ncnn-vulkan` on a temporary file or through an optional ONNX
runtime behind a cargo feature. Because steps return `Vec<Page>` and receive
the device profile through `PageContext`, no change to the engine is needed:
the step can upscale only pages smaller than the target resolution and leave
the final fit to `resize`.