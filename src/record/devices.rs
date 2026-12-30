//! Resolve PulseAudio / PipeWire-Pulse source names at capture time. Listing a
//! device never opens its stream. Camera paths are restricted to V4L2 nodes.
use super::*;
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct Source {
    pub id: String,
    pub label: String,
}
#[derive(Default)]
pub struct Devices {
    pub system: Vec<Source>,
    pub mic: Vec<Source>,
    pub cameras: Vec<Source>,
    pub warning: Option<String>,
}
pub(super) fn probe(mut cmd: Command, timeout: Duration) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut child = cmd
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let out = child.stdout.take().unwrap();
    let reader = thread::spawn(move || {
        let mut bytes = vec![];
        out.take(4 * 1024 * 1024)
            .read_to_end(&mut bytes)
            .map(|_| bytes)
    });
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "设备或媒体信息不可用");
            return Ok(reader.join().map_err(|_| anyhow::anyhow!("读取失败"))??);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!("查询媒体信息超时");
        }
        thread::sleep(Duration::from_millis(12));
    }
}
fn pulse(args: &[&str]) -> Result<Value> {
    let mut cmd = Command::new("pactl");
    cmd.env("LC_ALL", "C").args(["-f", "json"]).args(args);
    Ok(serde_json::from_slice(&probe(
        cmd,
        Duration::from_secs(3),
    )?)?)
}
fn parse_audio(sources: &Value, info: &Value) -> Result<(Vec<Source>, Vec<Source>)> {
    let mut sys = vec![];
    let mut mic = vec![];
    for value in sources.as_array().context("音源列表无效")? {
        let Some(id) = value["name"].as_str().filter(|n| !n.is_empty()) else {
            continue;
        };
        let label = value["description"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(id);
        let source = Source {
            id: id.into(),
            label: label.into(),
        };
        let monitor = value["properties"]["device.class"] == "monitor"
            || id.ends_with(".monitor")
            || value["monitor_source"]
                .as_str()
                .is_some_and(|s| !s.is_empty() && s != "n/a");
        if monitor {
            sys.push(source)
        } else {
            mic.push(source)
        }
    }
    if let Some(sink) = info["default_sink_name"].as_str() {
        let target = format!("{sink}.monitor");
        sys.sort_by_key(|s| s.id != target);
    }
    if let Some(id) = info["default_source_name"].as_str() {
        mic.sort_by_key(|s| s.id != id);
    }
    Ok((sys, mic))
}
pub(super) fn camera_id(node: &str) -> bool {
    node.strip_prefix("/dev/video").is_some_and(|suffix| {
        !suffix.is_empty() && suffix.len() <= 5 && suffix.bytes().all(|b| b.is_ascii_digit())
    })
}
impl Devices {
    pub fn list() -> Self {
        let cameras = cameras();
        let audio = pulse(&["list", "sources"])
            .and_then(|sources| parse_audio(&sources, &pulse(&["info"]).unwrap_or_default()));
        match audio {
            Ok((system, mic)) => Self {
                system,
                mic,
                cameras,
                warning: None,
            },
            Err(e) => Self {
                cameras,
                warning: Some(format!("未连接声音服务 · 可静音录制（{e}）")),
                ..Self::default()
            },
        }
    }
    pub fn resolve(&self, spec: &mut Plan) -> Result<()> {
        for (request, group, title) in [
            (&mut spec.system, &self.system, "系统声音"),
            (&mut spec.mic, &self.mic, "麦克风"),
            (&mut spec.camera, &self.cameras, "摄像头"),
        ] {
            if let Some(id) = request {
                let found = group
                    .iter()
                    .find(|s| id.is_empty() || s.id == *id)
                    .with_context(|| format!("未找到{title}设备，请刷新设备或关闭该选项"))?;
                id.clone_from(&found.id);
            }
        }
        Ok(())
    }
}
fn cameras() -> Vec<Source> {
    let mut list = vec![];
    if let Ok(nodes) = fs::read_dir("/sys/class/video4linux") {
        for node in nodes.flatten() {
            let id = format!("/dev/{}", node.file_name().to_string_lossy());
            if !camera_id(&id) || !Path::new(&id).exists() {
                continue;
            }
            let name = fs::read_to_string(node.path().join("name")).unwrap_or_default();
            list.push(Source {
                label: format!("{} · {id}", name.trim()),
                id,
            });
        }
    }
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn pulse_default_and_monitor_sources_never_swap() {
        let sources = json!([
            {"name":"old.monitor","description":"wrong"},
            {"name":"mic1","monitor_source":""},
            {"name":"desk.monitor","description":"Monitor of Desktop","monitor_source":"desk"},
            {"name":"mic2","description":"USB","properties":{"device.class":"filter"}},
            {"name":"alt","properties":{"device.class":"monitor"}}
        ]);
        let info = json!({"default_source_name":"mic2","default_sink_name":"desk"});
        let (s, m) = parse_audio(&sources, &info).unwrap();
        assert_eq!(s[0].id, "desk.monitor");
        assert_eq!(m[0].id, "mic2");
        assert_eq!(m.len(), 2);
        assert_eq!(s.len(), 3);
        assert!(camera_id("/dev/video0"));
        for bad in [
            "/dev/video",
            "/dev/video1/../file",
            "video0",
            "/dev/video%02d",
        ] {
            assert!(!camera_id(bad))
        }
    }
}
