use super::*;
use anyhow::{Context as _, bail};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub area: Option<Rect>,
    pub plan: Plan,
    pub private: bool,
    pub setup: bool,
}
impl Request {
    pub fn studio() -> Self {
        Self {
            area: None,
            private: false,
            setup: true,
            plan: Plan {
                delay: 3,
                edit: true,
                ..Default::default()
            },
        }
    }
    pub fn parse(args: &[String]) -> Result<Self> {
        if args.is_empty() {
            return Ok(Self::studio());
        }
        let mut req = Self {
            area: None,
            private: false,
            setup: false,
            plan: Plan::default(),
        };
        let mut iter = args.iter();
        let mut screen = false;
        while let Some(arg) = iter.next() {
            let mut next = || iter.next().with_context(|| format!("{arg} 缺少参数"));
            let p = &mut req.plan;
            match arg.as_str() {
                "--rect" => {
                    ensure!(req.area.is_none(), "请只指定一个范围");
                    req.area = crate::parse_capture(&[arg.clone(), next()?.clone()])?.initial
                }
                "--screen" => screen = true,
                "--fps" => p.fps = next()?.parse()?,
                "--delay" => p.delay = next()?.parse()?,
                "--mic" => p.mic = Some(String::new()),
                "--mic-source" => p.mic = Some(next()?.clone()),
                "--system" => p.system = Some(String::new()),
                "--system-source" => p.system = Some(next()?.clone()),
                "--camera" => p.camera = Some(next()?.clone()),
                "--camera-size" => p.camera_size = next()?.parse()?,
                "--camera-rect" => p.round = false,
                "--no-mirror" => p.mirror = false,
                "--corner" => {
                    p.corner = match next()?.as_str() {
                        "tl" => record::Corner::TopLeft,
                        "tr" => record::Corner::TopRight,
                        "bl" => record::Corner::BottomLeft,
                        "br" => record::Corner::BottomRight,
                        _ => bail!("位置可用 tl / tr / bl / br"),
                    }
                }
                "--encoder" => {
                    p.engine = match next()?.as_str() {
                        "auto" => record::Engine::Auto,
                        "cpu" => record::Engine::Software,
                        "jetson" => record::Engine::Jetson,
                        _ => bail!("可用编码器 auto / cpu / jetson"),
                    }
                }
                "--no-cursor" => p.cursor = false,
                "--cursor" => p.cursor = true,
                "--clicks" => p.clicks = true,
                "--modifiers" => p.modifiers = true,
                "--edit" => p.edit = true,
                "--setup" => req.setup = true,
                "--private" => req.private = true,
                _ => bail!("未知录屏参数 {arg}"),
            }
        }
        ensure!(
            screen != req.area.is_some(),
            "请明确选择 --screen 或 --rect x,y,w,h"
        );
        req.plan.validate()?;
        Ok(req)
    }
}
#[cfg(test)]
mod tests {
    use super::{Rect, Request, Result};
    fn parse(s: &str) -> Result<Request> {
        Request::parse(&s.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
    }
    #[test]
    fn cli_requires_explicit_scope_and_device_consent() {
        assert!(parse("").unwrap().setup);
        let q = parse("--rect 0,7,640,480 --fps 24 --edit --mic --no-cursor").unwrap();
        assert_eq!(q.area, Some(Rect::new(0, 7, 640, 480)));
        assert_eq!(q.plan.fps, 24);
        assert!(q.plan.mic.is_some() && !q.plan.cursor && q.plan.system.is_none());
        assert_eq!(parse("--screen").unwrap().plan.audio_label(), "无声");
        assert!(!q.plan.clicks && !q.plan.modifiers);
        let hinted = parse("--screen --clicks --modifiers --no-cursor").unwrap();
        assert!(hinted.plan.clicks && hinted.plan.modifiers && !hinted.plan.cursor);
        for bad in [
            "--mic",
            "--screen --fps 0",
            "--screen --camera /etc/group",
            "--screen --rect 0,0,20,20",
            "--rect 1,1,1",
        ] {
            assert!(parse(bad).is_err())
        }
    }
}
