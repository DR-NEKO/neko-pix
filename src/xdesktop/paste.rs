//! One explicit opt-in per screenshot. Only the client that owned the
//! original keyboard focus may receive a paste. Never redirect to whatever
//! happens to be under the pointer, or inject an unaddressed global shortcut.
use super::*;
use x11rb::protocol::res::{ClientIdMask, ClientIdSpec, ConnectionExt as _};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    client: Window,
    focus: Window,
    pid: u32,
    class: String,
}
impl Desktop {
    pub(crate) fn process(&self, window: Window) -> Option<u32> {
        let reply = self
            .conn
            .res_query_client_ids(&[ClientIdSpec {
                client: window,
                mask: ClientIdMask::LOCAL_CLIENT_PID,
            }])
            .ok()?
            .reply()
            .ok()?;
        reply
            .ids
            .into_iter()
            .find_map(|item| item.value.first().copied())
            .filter(|&pid| pid > 1)
    }
    fn paste_identity(&self, focus: Window) -> Option<Target> {
        let client = self.property(self.root(), self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)?;
        if client <= 1 || focus <= 1 || self.frame(focus).ok()? != self.frame(client).ok()? {
            return None;
        }
        let pid = self.process(client)?;
        if pid == std::process::id() || self.process(focus)? != pid {
            return None;
        }
        let props = self
            .conn
            .get_property(false, client, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()?
            .reply()
            .ok()?;
        let class = props
            .value
            .split(|&v| v == 0)
            .rfind(|part| !part.is_empty())?;
        let class = String::from_utf8_lossy(class)
            .chars()
            .filter(|c| !c.is_control())
            .take(48)
            .collect::<String>();
        if class.trim().is_empty() {
            return None;
        }
        Some(Target {
            client,
            focus,
            pid,
            class,
        })
    }
    pub fn return_target(&self) -> Option<Target> {
        let version = self.conn.res_query_version(1, 2).ok()?.reply().ok()?;
        if (version.server_major, version.server_minor) < (1, 2) {
            return None;
        }
        self.paste_identity(self.focused()?)
    }
}
impl Target {
    pub fn name(&self) -> &str {
        &self.class
    }
    pub fn confirm(&self, d: &Desktop, editor: Window) -> bool {
        // The overlay owns focus here. Openbox clears _NET_ACTIVE_WINDOW
        // until it is unmapped, so check the restored active client in send().
        d.focused() == Some(editor)
            && d.process(self.client) == Some(self.pid)
            && d.process(self.focus) == Some(self.pid)
    }
    /// XSendEvent is addressed to the verified focus window. Unlike XTEST it
    /// cannot be redirected by a focus race. Some applications ignore it,
    /// which leaves an ordinary image on the clipboard for manual paste.
    pub fn send(&self, d: &Desktop) -> Result<()> {
        let owner = d
            .conn
            .get_selection_owner(d.atoms.CLIPBOARD)?
            .reply()?
            .owner;
        ensure!(
            owner > 1 && d.process(owner) == Some(std::process::id()),
            "剪贴板已变化"
        );
        let (code, mods) = Keymap::read(&d.conn)?.parse("ctrl-v")?;
        ensure!(mods == 4, "当前键盘布局不支持粘回");
        ensure!(d.return_target().as_ref() == Some(self), "焦点已变化");
        for response_type in [KEY_PRESS_EVENT, KEY_RELEASE_EVENT] {
            d.conn
                .send_event(
                    false,
                    self.focus,
                    EventMask::NO_EVENT,
                    KeyPressEvent {
                        response_type,
                        detail: code,
                        time: x11rb::CURRENT_TIME,
                        root: d.root(),
                        event: self.focus,
                        state: KeyButMask::CONTROL,
                        same_screen: true,
                        ..Default::default()
                    },
                )?
                .check()?;
        }
        d.conn.flush()?;
        Ok(())
    }
}
