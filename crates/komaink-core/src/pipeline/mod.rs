//! Composable pipeline: specification (TOML/CLI) and execution.

mod params;

pub use params::Params;

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use toml::{Table, Value};

use crate::page::{Page, PageContext};
use crate::{Error, Result};

/// A processing step applied to every page.
///
/// Steps may return zero, one or many pages (e.g. `split` turns a spread
/// into two pages). New steps (such as AI upscalers) only need to implement
/// this trait and be registered in [`crate::steps`].
pub trait Step: Send + Sync {
    fn name(&self) -> &'static str;
    fn apply(&self, page: Page, ctx: &PageContext) -> Result<Vec<Page>>;
}

/// Declarative description of a step: its name, whether it is enabled and its parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Table", into = "Table")]
pub struct StepSpec {
    pub name: String,
    pub enabled: bool,
    pub params: Table,
}

impl StepSpec {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            enabled: true,
            params: Table::new(),
        }
    }

    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.params.insert(key.to_string(), value.into());
        self
    }
}

impl TryFrom<Table> for StepSpec {
    type Error = String;

    fn try_from(mut t: Table) -> std::result::Result<Self, String> {
        let name = match t.remove("name") {
            Some(Value::String(s)) => s,
            Some(_) => return Err("pipeline step 'name' must be a string".into()),
            None => return Err("pipeline step is missing 'name'".into()),
        };
        let enabled = match t.remove("enabled") {
            None => true,
            Some(Value::Boolean(b)) => b,
            Some(_) => return Err(format!("step '{name}': 'enabled' must be a boolean")),
        };
        Ok(Self {
            name,
            enabled,
            params: t,
        })
    }
}

impl From<StepSpec> for Table {
    fn from(s: StepSpec) -> Table {
        let mut t = Table::new();
        t.insert("name".into(), Value::String(s.name));
        if !s.enabled {
            t.insert("enabled".into(), Value::Boolean(false));
        }
        for (k, v) in s.params {
            t.insert(k, v);
        }
        t
    }
}

/// Ordered list of steps, as written in TOML with `[[pipeline.step]]`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineSpec {
    #[serde(default)]
    pub step: Vec<StepSpec>,
}

/// A modification requested from the command line.
#[derive(Clone, Debug, PartialEq)]
pub enum PipelineOverride {
    /// `--pipeline a,b,c`: replace the step order (existing params are kept).
    Replace(Vec<String>),
    /// `--step name:k=v,...`: enable/update a step, appending it if missing.
    Step { name: String, params: Table },
    /// `--set name.key=value`: change a parameter of an existing step.
    Set {
        name: String,
        key: String,
        value: Value,
    },
    /// `--no-step name`: disable a step.
    Disable(String),
}

impl PipelineSpec {
    fn position(&self, name: &str) -> Option<usize> {
        self.step.iter().position(|s| s.name == name)
    }

    pub fn apply(&mut self, o: &PipelineOverride) -> Result<()> {
        match o {
            PipelineOverride::Replace(names) => {
                let mut old = std::mem::take(&mut self.step);
                for name in names {
                    let spec = match old.iter().position(|s| &s.name == name) {
                        Some(i) => {
                            let mut s = old.remove(i);
                            s.enabled = true;
                            s
                        }
                        None => StepSpec::new(name),
                    };
                    self.step.push(spec);
                }
            }
            PipelineOverride::Step { name, params } => match self.position(name) {
                Some(i) => {
                    let s = &mut self.step[i];
                    s.enabled = true;
                    for (k, v) in params {
                        s.params.insert(k.clone(), v.clone());
                    }
                }
                None => self.step.push(StepSpec {
                    name: name.clone(),
                    enabled: true,
                    params: params.clone(),
                }),
            },
            PipelineOverride::Set { name, key, value } => {
                let i = self.position(name).ok_or_else(|| {
                    Error::Pipeline(format!(
                        "cannot set '{name}.{key}': step '{name}' is not in the pipeline (add it with --step {name})"
                    ))
                })?;
                let s = &mut self.step[i];
                if key == "enabled" {
                    s.enabled = value.as_bool().ok_or_else(|| {
                        Error::Pipeline(format!("'{name}.enabled' must be true or false"))
                    })?;
                } else {
                    s.params.insert(key.clone(), value.clone());
                }
            }
            PipelineOverride::Disable(name) => {
                let mut found = false;
                for s in self.step.iter_mut().filter(|s| &s.name == name) {
                    s.enabled = false;
                    found = true;
                }
                if !found {
                    return Err(Error::Pipeline(format!(
                        "step '{name}' is not in the pipeline"
                    )));
                }
            }
        }
        Ok(())
    }

    pub fn to_toml(&self) -> std::result::Result<String, toml::ser::Error> {
        #[derive(Serialize)]
        struct Wrapper<'a> {
            pipeline: &'a PipelineSpec,
        }
        toml::to_string_pretty(&Wrapper { pipeline: self })
    }

    /// Short one-line description, e.g. `split > autocrop > resize`.
    pub fn summary(&self) -> String {
        self.step
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(" > ")
    }
}

/// Parses a CLI value, accepting TOML literals (numbers, booleans, strings) or bare strings.
pub fn parse_value(raw: &str) -> Value {
    let raw = raw.trim();
    toml::from_str::<Table>(&format!("v = {raw}"))
        .ok()
        .and_then(|mut t| t.remove("v"))
        .unwrap_or_else(|| Value::String(raw.to_string()))
}

/// Parses `name` or `name:key=value,key=value`.
pub fn parse_step_arg(arg: &str) -> Result<PipelineOverride> {
    let (name, rest) = arg.split_once(':').unwrap_or((arg, ""));
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Pipeline(format!("invalid --step '{arg}'")));
    }
    let mut params = Table::new();
    for pair in rest.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').ok_or_else(|| {
            Error::Pipeline(format!(
                "invalid parameter '{pair}' in --step '{arg}' (expected key=value)"
            ))
        })?;
        params.insert(k.trim().to_string(), parse_value(v));
    }
    Ok(PipelineOverride::Step {
        name: name.to_string(),
        params,
    })
}

/// Parses `name.key=value`.
pub fn parse_set_arg(arg: &str) -> Result<PipelineOverride> {
    let err = || Error::Pipeline(format!("invalid --set '{arg}' (expected step.key=value)"));
    let (lhs, value) = arg.split_once('=').ok_or_else(err)?;
    let (name, key) = lhs.trim().split_once('.').ok_or_else(err)?;
    if name.is_empty() || key.is_empty() {
        return Err(err());
    }
    Ok(PipelineOverride::Set {
        name: name.to_string(),
        key: key.to_string(),
        value: parse_value(value),
    })
}

/// Parses `a,b,c`.
pub fn parse_pipeline_arg(arg: &str) -> PipelineOverride {
    PipelineOverride::Replace(
        arg.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
    )
}

/// An executable pipeline built from a [`PipelineSpec`].
pub struct Pipeline {
    steps: Vec<(usize, Box<dyn Step>)>,
}

/// A snapshot after an enabled step, or the source when `spec_index` is None.
pub struct TraceStage {
    pub spec_index: Option<usize>,
    pub pages: Vec<Page>,
    /// The input page index for each output page.
    pub parents: Vec<usize>,
    pub elapsed: Duration,
}

pub struct PipelineTrace {
    pub stages: Vec<TraceStage>,
}

impl PipelineTrace {
    /// Indices of the ancestors of a zero-based final output page.
    pub fn lineage(&self, part: usize) -> Result<Vec<usize>> {
        let last = self.stages.last().expect("trace includes source");
        if part >= last.pages.len() {
            return Err(Error::Pipeline(format!(
                "part {} does not exist (pipeline produced {} images)",
                part + 1,
                last.pages.len()
            )));
        }
        let mut indices = vec![0; self.stages.len()];
        let mut current = part;
        for i in (0..self.stages.len()).rev() {
            indices[i] = current;
            if i > 0 {
                current = self.stages[i].parents[current];
            }
        }
        Ok(indices)
    }
}

impl Pipeline {
    /// Builds enabled steps; disabled steps are still validated.
    pub fn build(spec: &PipelineSpec) -> Result<Self> {
        let mut steps = Vec::new();
        for (index, s) in spec.step.iter().enumerate() {
            let step = crate::steps::build_step(s)?;
            if s.enabled {
                steps.push((index, step));
            }
        }
        Ok(Self { steps })
    }

    pub fn run(&self, page: Page, ctx: &PageContext) -> Result<Vec<Page>> {
        let mut pages = vec![page];
        for (_, step) in &self.steps {
            let mut next = Vec::with_capacity(pages.len());
            for p in pages {
                next.extend(step.apply(p, ctx)?);
            }
            pages = next;
        }
        Ok(pages)
    }

    pub fn step_names(&self) -> Vec<&'static str> {
        self.steps.iter().map(|(_, s)| s.name()).collect()
    }

    /// Runs every enabled step and records the output and page lineage.
    pub fn run_traced(&self, page: Page, ctx: &PageContext) -> Result<PipelineTrace> {
        let mut stages = Vec::new();
        self.run_observed(page, ctx, |spec_index, pages, parents, elapsed| {
            stages.push(TraceStage {
                spec_index,
                pages: pages.to_vec(),
                parents: parents.to_vec(),
                elapsed,
            });
            Ok(())
        })?;
        Ok(PipelineTrace { stages })
    }

    /// Runs the pipeline while observing each stage without retaining its images.
    ///
    /// The observer receives the source first, then each enabled step. Parent
    /// indices map output pages to the preceding stage. Observer time is not
    /// included in the elapsed step time.
    pub fn run_observed(
        &self,
        page: Page,
        ctx: &PageContext,
        mut observe: impl FnMut(Option<usize>, &[Page], &[usize], Duration) -> Result<()>,
    ) -> Result<Vec<Page>> {
        let mut pages = vec![page];
        observe(None, &pages, &[], Duration::ZERO)?;
        for (index, step) in &self.steps {
            let start = Instant::now();
            let mut next = Vec::new();
            let mut parents = Vec::new();
            for (parent, page) in pages.into_iter().enumerate() {
                let produced = step.apply(page, ctx)?;
                parents.extend(std::iter::repeat(parent).take(produced.len()));
                next.extend(produced);
            }
            observe(Some(*index), &next, &parents, start.elapsed())?;
            pages = next;
        }
        Ok(pages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::ReadingDirection;
    use crate::profile::ProfileRegistry;
    use image::{DynamicImage, Rgb, RgbImage};

    fn spec() -> PipelineSpec {
        PipelineSpec {
            step: vec![
                StepSpec::new("split"),
                StepSpec::new("denoise").disabled(),
                StepSpec::new("sharpen").with("sigma", 1.0),
            ],
        }
    }

    #[test]
    fn toml_roundtrip() {
        let s = spec();
        let parsed: toml::Table = toml::from_str(&s.to_toml().unwrap()).unwrap();
        let back: PipelineSpec = parsed["pipeline"].clone().try_into().unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn cli_overrides() {
        let mut s = spec();
        s.apply(&parse_step_arg("sharpen:sigma=2,amount=0.5").unwrap())
            .unwrap();
        s.apply(&parse_step_arg("denoise").unwrap()).unwrap();
        s.apply(&parse_set_arg("split.mode=rotate").unwrap())
            .unwrap();
        s.apply(&PipelineOverride::Disable("split".into())).unwrap();
        s.apply(&parse_step_arg("quantize:levels=8").unwrap())
            .unwrap();
        assert_eq!(s.step[2].params["sigma"], Value::Integer(2));
        assert_eq!(s.step[2].params["amount"], Value::Float(0.5));
        assert!(s.step[1].enabled);
        assert!(!s.step[0].enabled);
        assert_eq!(s.step[0].params["mode"], Value::String("rotate".into()));
        assert_eq!(s.summary(), "denoise > sharpen > quantize");
        assert!(s.apply(&parse_set_arg("resize.width=10").unwrap()).is_err());
    }

    #[test]
    fn replace_keeps_params() {
        let mut s = spec();
        s.apply(&parse_pipeline_arg("sharpen, resize")).unwrap();
        assert_eq!(s.summary(), "sharpen > resize");
        assert_eq!(s.step[0].params["sigma"], Value::Float(1.0));
    }

    #[test]
    fn unknown_step_and_param_are_rejected() {
        let bad = PipelineSpec {
            step: vec![StepSpec::new("nope")],
        };
        assert!(matches!(Pipeline::build(&bad), Err(Error::UnknownStep(_))));
        let bad = PipelineSpec {
            step: vec![StepSpec::new("sharpen").with("sigmaa", 1.0)],
        };
        let err = Pipeline::build(&bad).err().unwrap().to_string();
        assert!(err.contains("sigmaa"), "{err}");
    }

    #[test]
    fn trace_tracks_split_ancestors_and_matches_normal_execution() {
        let registry = ProfileRegistry::builtin();
        let profile = registry.get("kobo-sage").unwrap();
        let ctx = PageContext {
            profile,
            direction: ReadingDirection::Ltr,
            index: 0,
            total: 1,
        };
        let spec = PipelineSpec {
            step: vec![
                StepSpec::new("split"),
                StepSpec::new("denoise").disabled(),
                StepSpec::new("levels").with("auto", false),
            ],
        };
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(20, 10, |x, _| {
            if x < 10 {
                Rgb([20, 20, 20])
            } else {
                Rgb([200, 200, 200])
            }
        }));
        let pipeline = Pipeline::build(&spec).unwrap();
        let trace = pipeline.run_traced(Page::new(image.clone()), &ctx).unwrap();
        assert_eq!(
            trace
                .stages
                .iter()
                .map(|s| s.spec_index)
                .collect::<Vec<_>>(),
            vec![None, Some(0), Some(2)]
        );
        assert_eq!(trace.lineage(1).unwrap(), vec![0, 1, 1]);
        let result = pipeline.run(Page::new(image), &ctx).unwrap();
        assert_eq!(
            trace.stages[2].pages[1].image.to_rgb8(),
            result[1].image.to_rgb8()
        );
        assert_ne!(result[0].image.to_rgb8(), result[1].image.to_rgb8());
        assert!(trace.lineage(2).is_err());
        let mut observed = Vec::new();
        let pages = pipeline
            .run_observed(
                trace.stages[0].pages[0].clone(),
                &ctx,
                |index, pages, parents, _| {
                    observed.push((index, pages.len(), parents.to_vec()));
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(
            observed,
            vec![
                (None, 1, vec![]),
                (Some(0), 2, vec![0, 0]),
                (Some(2), 2, vec![0, 1])
            ]
        );
        assert_eq!(pages[1].image.to_rgb8(), result[1].image.to_rgb8());
        assert!(pipeline
            .run_observed(trace.stages[0].pages[0].clone(), &ctx, |_, _, _, _| Err(
                Error::Pipeline("observer failed".into())
            ),)
            .is_err());
    }

    #[test]
    fn trace_reports_empty_output() {
        struct DropPage;
        impl Step for DropPage {
            fn name(&self) -> &'static str {
                "drop"
            }
            fn apply(&self, _: Page, _: &PageContext) -> Result<Vec<Page>> {
                Ok(Vec::new())
            }
        }
        let registry = ProfileRegistry::builtin();
        let ctx = PageContext {
            profile: registry.get("kobo-sage").unwrap(),
            direction: ReadingDirection::Rtl,
            index: 0,
            total: 1,
        };
        let pipeline = Pipeline {
            steps: vec![(0, Box::new(DropPage))],
        };
        let trace = pipeline
            .run_traced(Page::new(DynamicImage::new_rgb8(1, 1)), &ctx)
            .unwrap();
        assert!(trace.stages[1].pages.is_empty());
        assert!(trace.lineage(0).is_err());
    }
}
