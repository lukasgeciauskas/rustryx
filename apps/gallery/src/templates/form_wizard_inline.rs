//! Upstream template `form-wizard-inline` ("Inline Wizard"): continuous integration set up
//! as one vertical stepper whose steps expand in place: the repository and its triggers,
//! the pipeline (jobs, runner, Node version), three steps that check themselves on a timer
//! (connect, inspect, a trial run that fails when a job outgrows the runner, with the way
//! back), and a review that enables it. Settled steps collapse to a one-line summary and
//! reopen from their row.

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Window, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::{
    CheckboxList, CheckboxListItem, LabelPosition, LabelSpacing, RadioList, RadioListItem, Switch,
};
use rustryx::components::containers::{Card, CardVariant};
use rustryx::components::feedback::{Banner, BannerStatus};
use rustryx::components::field::{
    FieldStatus, FieldStatusVariant, FormLayout, InputStatus, Optionality, StatusType,
};
use rustryx::components::icon::{Icon, IconSize};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeader, LayoutHeight, Orientation, SpacingStep, Stack, StackAlign,
    StackItem, StackItemSize, StackWrap,
};
use rustryx::components::metadata::{MetadataList, MetadataListItem, MetadataOrientation};
use rustryx::components::selector::Selector;
use rustryx::components::status::{Spinner, SpinnerShade, SpinnerSize};
use rustryx::components::stepper::{IndicatorPosition, Step, StepIndicator, StepStatus, Stepper};
use rustryx::components::text::{
    Heading, HeadingLevel, Justify, Text, TextColor, TextType, TextWeight, TextWrap,
};
use rustryx::prelude::{ElementSize, LogicalStyled};
use rustryx::primitives::announce::{Politeness, announce};

use super::after;
use super::icons::{icon, outline};
use super::kit::{locale_int, selector_options, toast};

/// Upstream `REPOS` entries.
struct Repo {
    id: &'static str,
    name: &'static str,
    branch: &'static str,
    package_manager: &'static str,
    lockfile: &'static str,
    test_runner: &'static str,
    test_count: i64,
    description: &'static str,
}

/// Upstream `REPOS`.
const REPOS: [Repo; 3] = [
    Repo {
        id: "web",
        name: "northwind/web",
        branch: "main",
        package_manager: "pnpm 11",
        lockfile: "pnpm-lock.yaml",
        test_runner: "Vitest",
        test_count: 1284,
        description: "Marketing site and the signed-in dashboard.",
    },
    Repo {
        id: "api",
        name: "northwind/api",
        branch: "main",
        package_manager: "npm 10",
        lockfile: "package-lock.json",
        test_runner: "Jest",
        test_count: 862,
        description: "GraphQL gateway and the billing workers.",
    },
    Repo {
        id: "design",
        name: "northwind/design-system",
        branch: "trunk",
        package_manager: "pnpm 11",
        lockfile: "pnpm-lock.yaml",
        test_runner: "Vitest",
        test_count: 431,
        description: "Component library published to the internal registry.",
    },
];

/// Upstream `TRIGGERS`: id, label and description.
const TRIGGERS: [(&str, &str, &str); 3] = [
    (
        "pr",
        "Pull requests",
        "Every push to a branch with an open pull request.",
    ),
    (
        "push",
        "Pushes to the default branch",
        "Direct commits and merges, after the fact.",
    ),
    (
        "tag",
        "Release tags",
        "Tags matching v*, so a release is verified before it ships.",
    ),
];

/// Upstream `JOBS` entries: `memory_gb` is why the trial run can fail.
struct Job {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    memory_gb: u32,
    seconds: u32,
}

/// Upstream `JOBS`.
const JOBS: [Job; 4] = [
    Job {
        id: "lint",
        label: "Lint",
        description: "ESLint and Prettier over the changed files. Needs 1 GB.",
        memory_gb: 1,
        seconds: 74,
    },
    Job {
        id: "unit",
        label: "Unit tests",
        description: "The full suite, sharded across the available cores. Needs 2 GB.",
        memory_gb: 2,
        seconds: 203,
    },
    Job {
        id: "build",
        label: "Production build",
        description: "The build that would ship, with bundle size reported. Needs 2 GB.",
        memory_gb: 2,
        seconds: 126,
    },
    Job {
        id: "e2e",
        label: "End-to-end tests",
        description: "Playwright against a preview deployment. Needs 4 GB.",
        memory_gb: 4,
        seconds: 391,
    },
];

/// Upstream `RUNNERS` entries.
struct Runner {
    id: &'static str,
    label: &'static str,
    memory_gb: u32,
    cores: u32,
    rate: &'static str,
}

/// Upstream `RUNNERS`.
const RUNNERS: [Runner; 3] = [
    Runner {
        id: "small",
        label: "Small",
        memory_gb: 2,
        cores: 2,
        rate: "$0.008",
    },
    Runner {
        id: "medium",
        label: "Medium",
        memory_gb: 4,
        cores: 4,
        rate: "$0.016",
    },
    Runner {
        id: "large",
        label: "Large",
        memory_gb: 8,
        cores: 8,
        rate: "$0.032",
    },
];

/// Upstream `NODE_VERSIONS`.
const NODE_VERSIONS: [(&str, &str); 3] = [
    ("22", "Node 22 · Active LTS"),
    ("20", "Node 20 · Maintenance"),
    ("24", "Node 24 · Current"),
];

/// Upstream `STEP_META`: whether a person answers the step, and its label.
const STEP_META: [(bool, &str); 6] = [
    (true, "Repository"),
    (true, "Pipeline"),
    (false, "Connect"),
    (false, "Inspect the project"),
    (false, "Trial run"),
    (true, "Review and enable"),
];

/// Upstream `AUTO_STEPS`.
const AUTO_STEPS: [usize; 3] = [2, 3, 4];

/// Upstream `NESTED_RAIL_PULL`: a sub-stepper's track under its parent's indicator.
const NESTED_RAIL_PULL: f32 = -28.;

/// Upstream `TICK_MS` and `SETTLE_MS`.
const TICK_MS: u64 = 800;
const SETTLE_MS: u64 = 560;

/// Upstream `AutoStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AutoStatus {
    Idle,
    Passed,
    Failed,
}

/// Upstream `AutoState`: an automatic step's result and how many checks landed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AutoState {
    status: AutoStatus,
    done: usize,
}

const IDLE: AutoState = AutoState {
    status: AutoStatus::Idle,
    done: 0,
};

/// A step's phase (upstream `phaseOf`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Pending,
    Running,
    Passed,
    Failed,
}

/// Upstream `duration`: "3m 12s".
fn duration(seconds: u32) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else {
        format!("{}m {:02}s", seconds / 60, seconds % 60)
    }
}

/// "1 job", "3 jobs".
fn jobs_word(n: usize) -> &'static str {
    if n == 1 { "job" } else { "jobs" }
}

/// The wizard's state.
pub struct InlineWizard {
    active: usize,
    /// Steps 2, 3 and 4's results.
    auto: [AutoState; 3],
    repo_id: SharedString,
    triggers: Vec<SharedString>,
    jobs: Vec<SharedString>,
    runner_id: SharedString,
    node_version: SharedString,
    strict_branches: bool,
    /// Bumped by every change, so a timer scheduled before it does nothing (upstream's
    /// effect cleanup).
    generation: u64,
    /// The generation a timer is waiting on.
    scheduled: Option<u64>,
    /// What the live region last said.
    announced: SharedString,
}

impl InlineWizard {
    fn new() -> Self {
        InlineWizard {
            active: 0,
            auto: [IDLE; 3],
            repo_id: "web".into(),
            triggers: vec!["pr".into()],
            jobs: vec!["lint".into(), "unit".into(), "build".into()],
            runner_id: "small".into(),
            node_version: "22".into(),
            strict_branches: true,
            generation: 0,
            scheduled: None,
            announced: SharedString::default(),
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        cx.notify();
    }

    fn repo(&self) -> &'static Repo {
        REPOS
            .iter()
            .find(|r| r.id == self.repo_id.as_ref())
            .unwrap_or(&REPOS[0])
    }

    fn runner(&self) -> &'static Runner {
        RUNNERS
            .iter()
            .find(|r| r.id == self.runner_id.as_ref())
            .unwrap_or(&RUNNERS[0])
    }

    fn selected_jobs(&self) -> Vec<&'static Job> {
        JOBS.iter()
            .filter(|j| self.jobs.iter().any(|id| id == j.id))
            .collect()
    }

    /// The job that wants more memory than the runner has: what the trial run trips on.
    fn starved_job(&self) -> Option<&'static Job> {
        let runner = self.runner();
        self.selected_jobs()
            .into_iter()
            .find(|j| j.memory_gb > runner.memory_gb)
    }

    fn trial_seconds(&self) -> u32 {
        38 + self.selected_jobs().iter().map(|j| j.seconds).sum::<u32>()
    }

    fn is_done(&self) -> bool {
        self.active >= STEP_META.len()
    }

    /// Upstream `triggerSummary`.
    fn trigger_summary(&self) -> String {
        let selected: Vec<&str> = TRIGGERS
            .iter()
            .filter(|(id, _, _)| self.triggers.iter().any(|t| t == id))
            .map(|(_, label, _)| *label)
            .collect();
        if selected.is_empty() {
            return "nothing yet".into();
        }
        selected
            .iter()
            .map(|l| l.to_lowercase())
            .collect::<Vec<_>>()
            .join(" and ")
            .replacen(
                "pushes to the default branch",
                &format!("pushes to {}", self.repo().branch),
                1,
            )
    }

    /// Upstream `checksFor`: what an automatic step does, id and label.
    fn checks_for(&self, step: usize) -> Vec<(&'static str, String)> {
        let repo = self.repo();
        match step {
            2 => vec![
                ("auth", "Authenticating as the Northwind CI app".into()),
                ("perms", format!("Confirming write access to {}", repo.name)),
                (
                    "hook",
                    format!("Registering a webhook for {}", self.trigger_summary()),
                ),
            ],
            3 => vec![
                ("manifest", "Reading package.json".into()),
                ("pm", "Detecting the package manager".into()),
                ("runner", "Locating the test runner".into()),
                (
                    "cache",
                    format!("Hashing {} for the cache key", repo.lockfile),
                ),
            ],
            4 => {
                let mut checks = vec![
                    (
                        "provision",
                        format!(
                            "Provisioning the {} runner",
                            self.runner().label.to_lowercase()
                        ),
                    ),
                    ("install", "Restoring the cache and installing".into()),
                ];
                checks.extend(
                    self.selected_jobs()
                        .into_iter()
                        .map(|job| (job.id, format!("Running {}", job.label.to_lowercase()))),
                );
                checks
            }
            _ => Vec::new(),
        }
    }

    /// Upstream's auto-advance effect: one timer at a time, ticking a check or settling
    /// the step and handing on.
    fn schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !AUTO_STEPS.contains(&self.active) || self.scheduled == Some(self.generation) {
            return;
        }
        let state = self.auto[self.active - 2];
        if state.status != AutoStatus::Idle {
            return;
        }
        self.scheduled = Some(self.generation);
        let generation = self.generation;
        let delay = if state.done >= self.checks_for(self.active).len() {
            SETTLE_MS
        } else {
            TICK_MS
        };
        let this = cx.entity();
        after(delay, window, cx, move |_, cx| {
            this.update(cx, |s, cx| s.tick(generation, cx));
        });
    }

    /// A timer fired: settle, fail on the starved job, or land the next check.
    fn tick(&mut self, generation: u64, cx: &mut Context<Self>) {
        if generation != self.generation || !AUTO_STEPS.contains(&self.active) {
            return;
        }
        let step = self.active;
        let checks = self.checks_for(step);
        let state = self.auto[step - 2];
        if state.status != AutoStatus::Idle {
            return;
        }
        if state.done >= checks.len() {
            self.auto[step - 2].status = AutoStatus::Passed;
            self.active += 1;
        } else {
            let failing = self
                .starved_job()
                .and_then(|job| checks.iter().position(|(id, _)| *id == job.id));
            if Some(state.done) == failing {
                self.auto[step - 2].status = AutoStatus::Failed;
            } else {
                self.auto[step - 2].done += 1;
            }
        }
        self.changed(cx);
    }

    /// Upstream `goToStep`: reopening a step throws away every automatic result from it on.
    fn go_to_step(&mut self, index: usize, cx: &mut Context<Self>) {
        self.active = index;
        for step in AUTO_STEPS {
            if step >= index {
                self.auto[step - 2] = IDLE;
            }
        }
        self.changed(cx);
    }

    /// Upstream `errorsByStep`: the human steps' field errors.
    fn errors(&self, step: usize) -> Vec<(&'static str, &'static str)> {
        match step {
            0 if self.triggers.is_empty() => vec![(
                "triggers",
                "Pick at least one event, or nothing would ever start a run.",
            )],
            1 if self.jobs.is_empty() => {
                vec![("jobs", "Pick at least one job for the pipeline to run.")]
            }
            _ => Vec::new(),
        }
    }

    fn current_errors(&self) -> Vec<(&'static str, &'static str)> {
        if self.is_done() {
            Vec::new()
        } else {
            self.errors(self.active)
        }
    }

    fn error_of(&self, field: &str) -> Option<&'static str> {
        self.current_errors()
            .into_iter()
            .find(|(f, _)| *f == field)
            .map(|(_, m)| m)
    }

    /// Upstream `confirmStep`.
    fn confirm_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current_errors().is_empty() {
            return;
        }
        if self.active == STEP_META.len() - 1 {
            toast("Continuous integration is on", "ci-enabled", window, cx);
        }
        self.active += 1;
        self.changed(cx);
    }

    /// Upstream `phaseOf`.
    fn phase_of(&self, index: usize) -> Phase {
        if STEP_META[index].0 {
            return if index < self.active {
                Phase::Passed
            } else {
                Phase::Pending
            };
        }
        match self.auto[index - 2].status {
            AutoStatus::Failed => Phase::Failed,
            AutoStatus::Passed => Phase::Passed,
            AutoStatus::Idle if index == self.active => Phase::Running,
            AutoStatus::Idle => Phase::Pending,
        }
    }

    /// Upstream `summaryFor`: what a settled step shows on its row.
    fn summary_for(&self, index: usize) -> Option<String> {
        if index >= self.active {
            return None;
        }
        let jobs = self.selected_jobs().len();
        let runner = self.runner();
        let repo = self.repo();
        Some(match index {
            0 => format!("{} \u{b7} {}", repo.name, self.trigger_summary()),
            1 => format!(
                "{jobs} {} \u{b7} {} runner, {} GB \u{b7} Node {}",
                jobs_word(jobs),
                runner.label.to_lowercase(),
                runner.memory_gb,
                self.node_version
            ),
            2 => "Connected \u{b7} webhook #4471 \u{b7} write access confirmed".into(),
            3 => format!(
                "{} \u{b7} {} \u{b7} {} tests found",
                repo.package_manager,
                repo.test_runner,
                locale_int(repo.test_count)
            ),
            4 => format!(
                "{jobs} {} passed in {}",
                jobs_word(jobs),
                duration(self.trial_seconds())
            ),
            5 => format!("Enabled \u{b7} {jobs} {} gate every merge", jobs_word(jobs)),
            _ => return None,
        })
    }

    /// Upstream `stepActions`: the confirm row every expanded human step ends with.
    fn step_actions(
        &self,
        label: &'static str,
        index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity();
        let count = self.current_errors().len();
        Stack::horizontal()
            .gap(SpacingStep::S2)
            .v_align(StackAlign::Center)
            .wrap(StackWrap::Wrap)
            .child(
                Button::new(
                    ElementId::Name(format!("inline-wizard-confirm-{index}").into()),
                    label,
                )
                .variant(ButtonVariant::Primary)
                .on_click({
                    let this = this.clone();
                    move |_, window, cx| this.update(cx, |s, cx| s.confirm_step(window, cx))
                }),
            )
            .when(index > 0, |el| {
                el.child(
                    Button::new(
                        ElementId::Name(format!("inline-wizard-back-{index}").into()),
                        "Back",
                    )
                    .variant(ButtonVariant::Ghost)
                    .on_click(move |_, _, cx| this.update(cx, |s, cx| s.go_to_step(index - 1, cx))),
                )
            })
            // A count, not a copy: every error is under its own field above.
            .when(count > 0, |el| {
                el.child(
                    FieldStatus::new(
                        ElementId::Name(format!("inline-wizard-problems-{index}").into()),
                        StatusType::Error,
                        if count == 1 {
                            "One problem above needs fixing first.".to_string()
                        } else {
                            format!("{count} problems above need fixing first.")
                        },
                    )
                    .variant(FieldStatusVariant::Detached),
                )
            })
            .into_any_element()
    }

    /// Upstream `autoBody`: an automatic step's checks, ticking through a nested stepper,
    /// and the way back when the trial run fails.
    fn auto_body(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let checks = self.checks_for(index);
        let state = self.auto[index - 2];
        let failed = state.status == AutoStatus::Failed;
        let dir = rustryx::i18n::use_direction(cx);
        let this = cx.entity();
        let runner = self.runner();
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(
                Stepper::new(ElementId::Name(format!("inline-wizard-checks-{index}").into()), state.done)
                    .orientation(Orientation::Vertical)
                    .density(ItemDensity::Compact)
                    .indicator_position(IndicatorPosition::OnTrack)
                    .label(format!("{} checks", STEP_META[index].1))
                    .margin_start(dir, px(NESTED_RAIL_PULL))
                    .steps(checks.into_iter().enumerate().map(|(i, (id, label))| {
                        let past = i < state.done;
                        let current = i == state.done;
                        let mut step = Step::new(label);
                        if past {
                            step = step.status(StepStatus::Success);
                        } else if current && failed {
                            step = step.status(StepStatus::Error);
                        }
                        step.indicator(if current && failed {
                            StepIndicator::Custom(Icon::new("error").size(IconSize::Sm).into_any_element())
                        } else if current {
                            StepIndicator::Custom(
                                Spinner::new(ElementId::Name(format!("inline-wizard-check-spinner-{id}").into()))
                                    .size(SpinnerSize::Sm)
                                    .shade(SpinnerShade::Inherit)
                                    .into_any_element(),
                            )
                        } else {
                            StepIndicator::Auto
                        })
                    })),
            )
            .children(self.starved_job().filter(|_| failed).map(|job| {
                // The recovery, not a retry: both fixes live on the pipeline step.
                Banner::new(
                    "inline-wizard-failure",
                    BannerStatus::Error,
                    format!("{} ran out of memory", job.label),
                )
                .description(format!(
                    "The job asked for {} GB and the {} runner has {} GB. Size the runner up, or drop the job from the pipeline.",
                    job.memory_gb,
                    runner.label.to_lowercase(),
                    runner.memory_gb
                ))
                .end_content(
                    Button::new("inline-wizard-back-to-pipeline", "Back to the pipeline")
                        .variant(ButtonVariant::Secondary)
                        .size(ElementSize::Sm)
                        .on_click(move |_, _, cx| this.update(cx, |s, cx| s.go_to_step(1, cx))),
                )
            }))
            .into_any_element()
    }

    /// The expanded body of the human steps.
    fn human_body(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let this = cx.entity();
        let set = |f: fn(&mut InlineWizard, SharedString)| {
            let this = this.clone();
            move |v: Option<SharedString>, _: &mut Window, cx: &mut App| {
                if let Some(v) = v {
                    this.update(cx, |s, cx| {
                        f(s, v);
                        s.changed(cx);
                    })
                }
            }
        };
        let list_status = |field: &str| self.error_of(field).map(InputStatus::error);
        let form = FormLayout::new(ElementId::Name(
            format!("inline-wizard-form-{index}").into(),
        ))
        .optionality(Optionality::Optional);
        let repo = self.repo();
        let runner = self.runner();
        Some(match index {
            0 => {
                let mut triggers = CheckboxList::new("inline-wizard-triggers", "Run the pipeline on")
                    .description("Every event you pick costs build minutes, so start with the one that gates a merge.")
                    .value(self.triggers.clone())
                    .on_change({
                        let this = this.clone();
                        move |v, _, cx| this.update(cx, |s, cx| {
                            s.triggers = v;
                            s.changed(cx);
                        })
                    })
                    .density(ItemDensity::Compact)
                    .items(TRIGGERS.iter().map(|(id, label, description)| {
                        CheckboxListItem::new_element(Text::new(*label)).value(*id).description(*description)
                    }));
                if let Some(status) = list_status("triggers") {
                    triggers = triggers.status(status);
                }
                form.child(
                    Selector::new(
                        "inline-wizard-repo",
                        "Repository",
                        REPOS
                            .iter()
                            .map(|r| {
                                rustryx::components::selector::SelectorOptionData::new(r.id)
                                    .label(r.name)
                            })
                            .collect::<Vec<_>>(),
                    )
                    .value(Some(self.repo_id.clone()))
                    .on_change(set(|s, v| s.repo_id = v))
                    .description(format!(
                        "{} Default branch is {}.",
                        repo.description, repo.branch
                    )),
                )
                .child(triggers)
                .child(self.step_actions("Continue", index, cx))
                .into_any_element()
            }
            1 => {
                let mut jobs = CheckboxList::new("inline-wizard-jobs", "Jobs")
                    .description("They run in parallel on one machine, so the largest appetite sets the size you need.")
                    .value(self.jobs.clone())
                    .on_change({
                        let this = this.clone();
                        move |v, _, cx| this.update(cx, |s, cx| {
                            s.jobs = v;
                            s.changed(cx);
                        })
                    })
                    .density(ItemDensity::Compact)
                    .items(JOBS.iter().map(|job| {
                        CheckboxListItem::new_element(Text::new(job.label)).value(job.id).description(job.description)
                    }));
                if let Some(status) = list_status("jobs") {
                    jobs = jobs.status(status);
                }
                form.child(jobs)
                    .child(
                        RadioList::new("inline-wizard-runner", "Runner", self.runner_id.clone())
                            .description("Charged per minute while a job is running.")
                            .on_change({
                                let this = this.clone();
                                move |v, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.runner_id = v;
                                        s.changed(cx);
                                    })
                                }
                            })
                            .items(RUNNERS.iter().map(|r| {
                                RadioListItem::new(
                                    r.id,
                                    format!("{} \u{b7} {} GB", r.label, r.memory_gb),
                                )
                                .description(format!("{} cores, {} per minute.", r.cores, r.rate))
                            })),
                    )
                    .child(
                        Selector::new(
                            "inline-wizard-node",
                            "Node version",
                            selector_options(&NODE_VERSIONS),
                        )
                        .value(Some(self.node_version.clone()))
                        .on_change(set(|s, v| s.node_version = v))
                        .description("Used for every job unless a job overrides it."),
                    )
                    .child(self.step_actions("Start checks", index, cx))
                    .into_any_element()
            }
            5 => form
                .child(
                    Card::new()
                        .variant(CardVariant::Muted)
                        .padding(SpacingStep::S4)
                        .child(
                            MetadataList::new("inline-wizard-review")
                                .orientation(MetadataOrientation::Vertical)
                                .child(
                                    MetadataListItem::new("Repository", Text::new(repo.name))
                                        .icon(icon(outline::PACKAGE).size(IconSize::Sm)),
                                )
                                .child(
                                    MetadataListItem::new(
                                        "Triggers",
                                        Text::new(self.trigger_summary()),
                                    )
                                    .icon(icon(outline::BOLT).size(IconSize::Sm)),
                                )
                                .child(
                                    MetadataListItem::new(
                                        "Runner",
                                        Text::new(format!(
                                            "{}, {} GB \u{b7} Node {}",
                                            runner.label, runner.memory_gb, self.node_version
                                        )),
                                    )
                                    .icon(icon(outline::CPU).size(IconSize::Sm)),
                                )
                                .child(
                                    MetadataListItem::new(
                                        "Toolchain",
                                        Text::new(format!(
                                            "{} \u{b7} {}, {} tests",
                                            repo.package_manager,
                                            repo.test_runner,
                                            locale_int(repo.test_count)
                                        )),
                                    )
                                    .icon(icon(outline::EXPERIMENT).size(IconSize::Sm)),
                                ),
                        ),
                )
                .child(
                    Switch::new(
                        "inline-wizard-strict",
                        "Require branches to be up to date before merging",
                        self.strict_branches,
                    )
                    .on_change(move |v, _, cx| {
                        this.update(cx, |s, cx| {
                            s.strict_branches = v;
                            s.changed(cx);
                        })
                    })
                    .label_position(LabelPosition::Start)
                    .label_spacing(LabelSpacing::Spread),
                )
                .child(self.step_actions("Enable continuous integration", index, cx))
                .into_any_element(),
            _ => return None,
        })
    }
}

impl Render for InlineWizard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.schedule(window, cx);
        // The timer moves between steps unasked, so its hand-offs are reported politely.
        let live: SharedString = if self.is_done() {
            "All checks passed. Ready to review and enable.".into()
        } else if !STEP_META[self.active].0 {
            format!(
                "{}: {}",
                STEP_META[self.active].1,
                if self.phase_of(self.active) == Phase::Failed {
                    "failed"
                } else {
                    "running"
                }
            )
            .into()
        } else {
            SharedString::default()
        };
        if live != self.announced {
            self.announced = live.clone();
            announce(live, Politeness::Polite, window, cx);
        }
        let this = cx.entity();
        let has_failure = AUTO_STEPS
            .iter()
            .any(|s| self.auto[s - 2].status == AutoStatus::Failed);
        let steps: Vec<Step> = STEP_META
            .iter()
            .enumerate()
            .map(|(index, (human, label))| {
                let phase = self.phase_of(index);
                let broken = !self.errors(index).is_empty();
                let mut step = Step::new(*label);
                if phase == Phase::Failed || broken {
                    step = step.status(StepStatus::Error);
                } else if phase == Phase::Passed {
                    step = step.status(StepStatus::Success);
                }
                step = step
                    .indicator(match phase {
                        Phase::Running => StepIndicator::Custom(
                            Spinner::new(ElementId::Name(
                                format!("inline-wizard-spinner-{index}").into(),
                            ))
                            .size(SpinnerSize::Sm)
                            .shade(SpinnerShade::Inherit)
                            .into_any_element(),
                        ),
                        Phase::Failed => StepIndicator::Custom(
                            Icon::new("error").size(IconSize::Sm).into_any_element(),
                        ),
                        _ => StepIndicator::Auto,
                    })
                    .disabled(index > self.active);
                // The trailing half of the row: what the step settled, and the word for
                // going back into it (the row itself is the control).
                if let Some(summary) = self.summary_for(index) {
                    step = step.end_content(
                        StackItem::new().size(StackItemSize::Fill).child(
                            Stack::horizontal()
                                .gap(SpacingStep::S3)
                                .v_align(StackAlign::Center)
                                .h_align(StackAlign::End)
                                .child(
                                    StackItem::new().size(StackItemSize::Fill).child(
                                        Text::new(summary)
                                            .text_type(TextType::Supporting)
                                            .color(TextColor::Secondary)
                                            .justify(Justify::End)
                                            .max_lines(1),
                                    ),
                                )
                                .child(
                                    Text::new(if *human { "Edit" } else { "Run again" })
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Accent)
                                        .weight(TextWeight::Medium)
                                        .text_wrap(TextWrap::Nowrap),
                                ),
                        ),
                    );
                }
                if index == self.active {
                    let body = if *human {
                        self.human_body(index, cx)
                    } else {
                        Some(self.auto_body(index, cx))
                    };
                    step = step.child(
                        Stack::vertical()
                            .padding_block_end(SpacingStep::S2)
                            .children(body),
                    );
                }
                step
            })
            .collect();
        Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(800.))
            .padding(SpacingStep::S5)
            .header(
                LayoutHeader::new().has_divider(false).child(
                    Stack::horizontal().gap(SpacingStep::S3).v_align(StackAlign::Center).child(
                        StackItem::new().size(StackItemSize::Fill).child(
                            Stack::vertical()
                                .gap(SpacingStep::S0_5)
                                .child(Heading::new(HeadingLevel::H1, "Set up continuous integration"))
                                .child(
                                    Text::new("Answer the first two steps and the rest check themselves.")
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                ),
                        ),
                    ),
                ),
            )
            .content(
                LayoutContent::new("inline-wizard-content").role(Role::Main).child(
                    Stack::vertical()
                        .gap(SpacingStep::S6)
                        .child(
                            Stepper::new("inline-wizard-stepper", self.active)
                                .orientation(Orientation::Vertical)
                                .label("Continuous integration setup progress")
                                .density(ItemDensity::Compact)
                                .on_step_click(move |index, _, cx| this.update(cx, |s, cx| s.go_to_step(index, cx)))
                                .steps(steps),
                        )
                        .when(has_failure, |el| {
                            el.child(
                                Text::new("Setup is paused at the failed step above. Fix what it found and the remaining checks will pick up from there.")
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            )
                        }),
                ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-form-wizard-inline", cx, |_, _| {
            InlineWizard::new()
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream `duration`.
    #[test]
    fn durations_read_as_upstream() {
        assert_eq!(duration(45), "45s");
        assert_eq!(duration(60), "1m 00s");
        assert_eq!(duration(441), "7m 21s");
    }
}
