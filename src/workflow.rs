//! Explicit, ordered local actions. Screen sources go through the same
//! capture path as an ordinary screenshot. No shell or user code execution.
mod feedback;
mod runner;
use crate::{
    Capture, Command,
    document::{Document, Rect},
    prefs::Prefs,
};
use anyhow::{Context as _, Result, bail, ensure};
use gpui::App;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
pub const COUNT: usize = 4;
pub const FIELD: usize = 10 + crate::routes::Route::ALL.len() * 2;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    Copy,
    Save,
    Pin,
    Collage,
    Text,
}
impl Step {
    pub const ALL: [Self; 5] = [Self::Copy, Self::Save, Self::Pin, Self::Collage, Self::Text];
    pub fn display(self) -> (&'static str, &'static str) {
        match self {
            Self::Copy => ("copy", "复制图片"),
            Self::Save => ("save", "保存"),
            Self::Pin => ("pin", "贴图"),
            Self::Collage => ("combine", "加入拼图"),
            Self::Text => ("ocr", "复制文字"),
        }
    }
    fn parse(k: &str) -> Result<Self> {
        Ok(match k.trim() {
            "copy" => Self::Copy,
            "save" => Self::Save,
            "pin" => Self::Pin,
            "collage" => Self::Collage,
            "text" => Self::Text,
            other => bail!("未知组合动作「{other}」，支持 copy、save、pin、collage、text"),
        })
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Plan([Option<Step>; 4]);
impl Plan {
    pub fn build(steps: &[Step]) -> Result<Self> {
        ensure!((1..=4).contains(&steps.len()), "请选择 1 到 4 个操作");
        ensure!(
            !steps.contains(&Step::Copy) || !steps.contains(&Step::Text),
            "图片和文字会相互覆盖，请只选择一种复制操作"
        );
        let mut plan = Self::default();
        for (i, op) in steps.iter().enumerate() {
            ensure!(!steps[..i].contains(op), "「{}」不能重复", op.display().1);
            plan.0[i] = Some(*op);
        }
        Ok(plan)
    }
    pub fn label(self) -> String {
        self.0
            .iter()
            .flatten()
            .map(|v| v.display().1)
            .collect::<Vec<_>>()
            .join("  →  ")
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pick {
    Area,
    Screen,
    Last,
    Preset,
}
impl Pick {
    pub fn title(self) -> &'static str {
        match self {
            Self::Area => "框选",
            Self::Screen => "当前屏",
            Self::Last => "上次选区",
            Self::Preset => "预设",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub key: String,
    pub pick: Pick,
    pub now: bool,
    pub private: bool,
    pub steps: Vec<Step>,
}
impl Profile {
    fn new(name: &str, steps: Vec<Step>) -> Self {
        Self {
            name: name.into(),
            key: String::new(),
            pick: Pick::Area,
            now: false,
            private: false,
            steps,
        }
    }
    pub fn toggle(&mut self, op: Step) {
        if self.steps.contains(&op) {
            self.steps.retain(|k| *k != op)
        } else {
            let other = match op {
                Step::Text => Some(Step::Copy),
                Step::Copy => Some(Step::Text),
                _ => None,
            };
            if let Some(i) = self.steps.iter().position(|v| Some(*v) == other) {
                self.steps[i] = op
            } else {
                self.steps.push(op)
            }
        }
    }
}
pub type Profiles = [Profile; COUNT];
pub fn defaults() -> Profiles {
    use Step::*;
    [
        Profile::new("截图归档", vec![Copy, Save, Pin]),
        Profile::new("收集素材", vec![Save, Collage]),
        Profile::new("提字对照", vec![Text, Pin]),
        Profile::new("快速拼图", vec![Copy, Collage]),
    ]
}
pub fn keys(profiles: &Profiles) -> [String; COUNT] {
    std::array::from_fn(|i| profiles[i].key.clone())
}
pub fn validate(profiles: &Profiles) -> Result<()> {
    for (i, p) in profiles.iter().enumerate() {
        let num = i + 1;
        ensure!(
            !p.name.trim().is_empty()
                && p.name.chars().count() <= 22
                && !p.name.chars().any(char::is_control),
            "动作 {num} 名称应为 1 至 22 个字符"
        );
        ensure!(
            p.key.len() <= 50 && !p.key.chars().any(char::is_control),
            "动作 {num} 的快捷键无效"
        );
        ensure!(
            p.key.is_empty() || !profiles[..i].iter().any(|o| o.key == p.key),
            "动作 {num} 的快捷键重复"
        );
        ensure!(
            !matches!(p.key.to_lowercase().as_str(), "f8" | "f9"),
            "F8 和 F9 用于录屏控制"
        );
        ensure!(p.pick != Pick::Area || !p.now, "框选需要确认");
        Plan::build(&p.steps).with_context(|| format!("动作 {num}"))?;
    }
    Ok(())
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Request {
    profile: Option<usize>,
    actions: Vec<Step>,
    spec: Capture,
    now: bool,
    files: Vec<PathBuf>,
}
impl Request {
    pub fn slot(index: usize) -> Self {
        Self {
            profile: Some(index),
            ..Default::default()
        }
    }
    pub fn parse(args: &[String]) -> Result<Self> {
        let mut out = Self::default();
        let mut capture = Vec::new();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--do" => {
                    ensure!(out.actions.is_empty(), "仅需指定一次 --do");
                    out.actions = it
                        .next()
                        .context("请指定动作，比如 copy,save,pin")?
                        .split(',')
                        .map(Step::parse)
                        .collect::<Result<_>>()?;
                    Plan::build(&out.actions)?;
                }
                "--file" => {
                    let path = PathBuf::from(it.next().context("缺少图片路径")?).canonicalize()?;
                    ensure!(
                        path.is_file() && out.files.len() < 32,
                        "一次最多处理 32 个本地图片文件"
                    );
                    out.files.push(path);
                }
                "--now" => out.now = true,
                "--profile" => {
                    let number: usize = it.next().context("缺少动作编号")?.parse()?;
                    ensure!(
                        (1..=COUNT).contains(&number) && out.profile.is_none(),
                        "组合动作编号范围为 1 到 4"
                    );
                    out.profile = Some(number - 1)
                }
                "--delay" | "--rect" => {
                    capture.push(arg.clone());
                    capture.push(
                        it.next()
                            .with_context(|| format!("{arg} 缺少参数"))?
                            .clone(),
                    )
                }
                _ => capture.push(arg.clone()),
            }
        }
        ensure!(
            out.profile.is_some() == out.actions.is_empty(),
            "请指定 --profile 1 到 4 或 --do 动作列表"
        );
        out.spec = crate::parse_capture(&capture)?;
        let area = out.has_area();
        if !out.files.is_empty() {
            ensure!(
                !out.now
                    && out.spec.delay == 0
                    && out.spec.pointer.is_none()
                    && !out.spec.repeat
                    && !out.spec.screen
                    && !out.spec.preset,
                "文件操作只支持 --rect 和 --private"
            );
        } else {
            ensure!(
                !out.now || area || out.profile.is_some(),
                "立即执行前请指定范围"
            );
        }
        Ok(out)
    }
    fn has_area(&self) -> bool {
        self.spec.initial.is_some() || self.spec.screen || self.spec.repeat || self.spec.preset
    }
    fn resolve(mut self, profiles: &Profiles) -> Result<(Plan, Capture, Vec<PathBuf>)> {
        if let Some(index) = self.profile {
            let p = profiles.get(index).context("没有这个组合动作")?;
            if !self.has_area() && self.files.is_empty() {
                self.spec.repeat = p.pick == Pick::Last;
                self.spec.screen = p.pick == Pick::Screen;
                self.spec.preset = p.pick == Pick::Preset;
                self.now |= p.now;
            }
            self.spec.private |= p.private;
            self.actions.clone_from(&p.steps);
        }
        ensure!(
            self.files.len() <= 32 && (!self.now || self.has_area()),
            "范围或文件数量无效"
        );
        let plan = Plan::build(&self.actions)?;
        self.spec.plan = Some(plan);
        self.spec.immediate = self.now;
        Ok((plan, self.spec, self.files))
    }
}
pub fn request(req: Request, cx: &mut App) -> Result<()> {
    ensure!(!busy(cx) && !crate::editor::busy(cx), "请先完成当前任务");
    let (plan, spec, files) = req.resolve(&cx.global::<Prefs>().profiles)?;
    if files.is_empty() {
        crate::command(Command::Custom(spec), cx)
    } else {
        runner::start(runner::Batch::files(files, plan, spec), cx)?
    }
    Ok(())
}
pub fn capture(doc: Document, area: Option<Rect>, plan: Plan, cx: &mut App) -> Result<()> {
    runner::start(runner::Batch::capture(doc, area, plan), cx)
}
pub fn busy(cx: &App) -> bool {
    cx.has_global::<runner::Running>()
}
pub fn cancel(cx: &mut App) {
    runner::cancel(cx)
}
pub fn done(message: impl Into<String>, cx: &mut App) {
    if !crate::editor::busy(cx) {
        feedback::show(feedback::Note::Finished(message.into()), cx);
    }
}
pub fn hide_feedback(cx: &mut App) -> bool {
    feedback::dismiss(cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(s: &str) -> Result<Request> {
        Request::parse(&s.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
    }
    #[test]
    fn actions_are_explicit_ordered_and_skip_unintended_clipboard_overwrite() {
        validate(&defaults()).unwrap();
        for arg in [
            "",
            "--do copy,copy",
            "--do text,copy",
            "--do run",
            "--profile 5",
            "--profile 1 --do pin",
            "--do save --now",
            "--do pin --rect 1,2,3,4 --screen",
        ] {
            assert!(args(arg).is_err(), "{arg}");
        }
        let (p, c, files) = args("--do pin,save,copy --private --rect 25,35,100,45 --now")
            .unwrap()
            .resolve(&defaults())
            .unwrap();
        assert!(c.immediate && c.private && files.is_empty());
        assert_eq!(p.label(), "贴图  →  保存  →  复制图片");
        assert_eq!(c.initial, Some(Rect::new(25, 35, 100, 45)));
    }
    #[test]
    fn profile_uses_pick_on_screen_and_never_turns_off_privacy() {
        let mut data = defaults();
        data[1].pick = Pick::Screen;
        data[1].now = true;
        data[1].private = true;
        let (_, spec, _) = args("--profile 2").unwrap().resolve(&data).unwrap();
        assert!(spec.screen && spec.immediate && spec.private);
        let (_, spec, _) = args("--profile 2 --last").unwrap().resolve(&data).unwrap();
        assert!(spec.repeat && !spec.screen && !spec.immediate && spec.private);
        data[1].toggle(Step::Copy);
        data[1].toggle(Step::Text);
        assert_eq!(data[1].steps, vec![Step::Save, Step::Collage, Step::Text]);
        data[1].key = "f8".into();
        assert!(validate(&data).is_err());
    }
}
