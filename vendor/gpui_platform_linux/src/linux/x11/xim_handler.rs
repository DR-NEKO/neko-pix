// NekoPix changes (Apache-2.0): serialize XIM startup and focus, reject stale replies,
// and translate the input method's preedit caret to GPUI UTF-16 offsets.
use x11rb::protocol::{Event, xproto};
use xim::{AHashMap, AttributeName, Client, ClientError, ClientHandler, InputStyle};

pub enum XimCallbackEvent {
    XimXEvent(x11rb::protocol::Event),
    XimPreeditEvent(xproto::Window, String, usize),
    XimCommitEvent(xproto::Window, String),
}

#[derive(Default)]
pub struct XimHandler {
    pub im_id: u16,
    pub ic_id: u16,
    pub connected: bool,
    pub window: xproto::Window,
    pub last_callback_event: Option<XimCallbackEvent>,
    ready: bool,
    creating_for: Option<xproto::Window>,
    preedit: String,
    spot: Option<(i16, i16)>,
}

impl XimHandler {
    pub fn new() -> Self {
        Self::default()
    }

    // FocusIn and GetIMValuesReply can arrive in either order. Opening an IC
    // with a zero window or IM id makes some servers reject the entire session.
    fn ensure_context<C: Client>(&mut self, client: &mut C) -> Result<(), ClientError> {
        if !self.ready
            || self.window == x11rb::NONE
            || self.connected
            || self.creating_for.is_some()
        {
            return Ok(());
        }
        let attributes = client
            .build_ic_attributes()
            .push(
                AttributeName::InputStyle,
                InputStyle::PREEDIT_CALLBACKS | InputStyle::STATUS_NOTHING,
            )
            .push(AttributeName::ClientWindow, self.window)
            .push(AttributeName::FocusWindow, self.window)
            .build();
        client.create_ic(self.im_id, attributes)?;
        self.creating_for = Some(self.window);
        Ok(())
    }

    pub fn focus<C: Client>(
        &mut self,
        client: &mut C,
        window: xproto::Window,
    ) -> Result<(), ClientError> {
        if window != self.window {
            self.blur(client)?;
            self.window = window;
        }
        self.ensure_context(client)
    }

    pub fn blur<C: Client>(&mut self, client: &mut C) -> Result<(), ClientError> {
        self.window = x11rb::NONE;
        self.spot = None;
        self.preedit.clear();
        if std::mem::take(&mut self.connected) {
            client.reset_ic(self.im_id, self.ic_id)?;
            client.unset_focus(self.im_id, self.ic_id)?;
            client.destroy_ic(self.im_id, self.ic_id)?;
        }
        Ok(())
    }

    pub fn reset<C: Client>(&mut self, client: &mut C) -> Result<(), ClientError> {
        self.preedit.clear();
        self.spot = None;
        if self.connected {
            client.reset_ic(self.im_id, self.ic_id)?;
        }
        Ok(())
    }

    pub fn set_spot<C: Client>(
        &mut self,
        client: &mut C,
        area: gpui::Bounds<gpui::ScaledPixels>,
    ) -> Result<(), ClientError> {
        let x = u32::from(area.origin.x + area.size.width) as i16;
        let y = u32::from(area.origin.y + area.size.height) as i16;
        if !self.connected || self.spot == Some((x, y)) {
            return Ok(());
        }
        let attributes = client
            .build_ic_attributes()
            .nested_list(AttributeName::PreeditAttributes, |b| {
                b.push(AttributeName::SpotLocation, xim::Point { x, y });
            })
            .build();
        client.set_ic_values(self.im_id, self.ic_id, attributes)?;
        self.spot = Some((x, y));
        Ok(())
    }

    fn publish_preedit(&mut self, caret: usize) {
        let cursor = self.preedit.chars().take(caret).map(char::len_utf16).sum();
        self.last_callback_event = Some(XimCallbackEvent::XimPreeditEvent(
            self.window,
            self.preedit.clone(),
            cursor,
        ));
    }

    fn current(&self, im: u16, ic: u16) -> bool {
        self.connected && self.im_id == im && self.ic_id == ic
    }
}

impl<C: Client<XEvent = xproto::KeyPressEvent>> ClientHandler<C> for XimHandler {
    fn handle_connect(&mut self, client: &mut C) -> Result<(), ClientError> {
        client.open("C")
    }

    fn handle_open(&mut self, client: &mut C, input_method_id: u16) -> Result<(), ClientError> {
        self.im_id = input_method_id;
        client.get_im_values(input_method_id, &[AttributeName::QueryInputStyle])
    }

    fn handle_get_im_values(
        &mut self,
        client: &mut C,
        _input_method_id: u16,
        _attributes: AHashMap<AttributeName, Vec<u8>>,
    ) -> Result<(), ClientError> {
        self.ready = true;
        self.ensure_context(client)
    }

    fn handle_create_ic(
        &mut self,
        client: &mut C,
        input_method_id: u16,
        input_context_id: u16,
    ) -> Result<(), ClientError> {
        if self.creating_for.take() != Some(self.window) {
            client.destroy_ic(input_method_id, input_context_id)?;
            return self.ensure_context(client);
        }
        client.set_focus(input_method_id, input_context_id)?;
        self.ic_id = input_context_id;
        self.connected = true;
        Ok(())
    }

    fn handle_commit(
        &mut self,
        _client: &mut C,
        input_method_id: u16,
        input_context_id: u16,
        text: &str,
    ) -> Result<(), ClientError> {
        if self.current(input_method_id, input_context_id) {
            self.preedit.clear();
            self.last_callback_event = Some(XimCallbackEvent::XimCommitEvent(
                self.window,
                String::from(text),
            ));
        }
        Ok(())
    }

    fn handle_forward_event(
        &mut self,
        _client: &mut C,
        input_method_id: u16,
        input_context_id: u16,
        _flag: xim::ForwardEventFlag,
        xev: C::XEvent,
    ) -> Result<(), ClientError> {
        if !self.current(input_method_id, input_context_id) || xev.event != self.window {
            return Ok(());
        }
        match xev.response_type {
            x11rb::protocol::xproto::KEY_PRESS_EVENT => {
                self.last_callback_event = Some(XimCallbackEvent::XimXEvent(Event::KeyPress(xev)));
            }
            x11rb::protocol::xproto::KEY_RELEASE_EVENT => {
                self.last_callback_event =
                    Some(XimCallbackEvent::XimXEvent(Event::KeyRelease(xev)));
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_close(&mut self, client: &mut C, _input_method_id: u16) -> Result<(), ClientError> {
        client.disconnect()
    }

    fn handle_preedit_draw(
        &mut self,
        _client: &mut C,
        input_method_id: u16,
        input_context_id: u16,
        caret: i32,
        chg_first: i32,
        chg_len: i32,
        _status: xim::PreeditDrawStatus,
        preedit_string: &str,
        _feedbacks: Vec<xim::Feedback>,
    ) -> Result<(), ClientError> {
        if !self.current(input_method_id, input_context_id) {
            return Ok(());
        }
        // XIM offsets count characters, while replace_range uses UTF-8 bytes.
        let offset = |n: i32| {
            self.preedit
                .char_indices()
                .nth(n.max(0) as usize)
                .map_or(self.preedit.len(), |(pos, _)| pos)
        };
        let start = offset(chg_first);
        let end = offset(chg_first.saturating_add(chg_len.max(0)));
        self.preedit.replace_range(start..end, preedit_string);
        // Older Fcitx XIM frontends leave the draw caret at zero and may
        // follow it with an explicit caret request. Otherwise use the end.
        self.publish_preedit(if caret > 0 {
            caret as usize
        } else {
            usize::MAX
        });
        Ok(())
    }

    fn handle_preedit_caret(
        &mut self,
        _client: &mut C,
        input_method_id: u16,
        input_context_id: u16,
        position: &mut i32,
        direction: xim::CaretDirection,
        _style: xim::CaretStyle,
    ) -> Result<(), ClientError> {
        if self.current(input_method_id, input_context_id) && !self.preedit.is_empty() {
            let len = self.preedit.chars().count();
            let caret = match direction {
                xim::CaretDirection::AbsolutePosition => (*position).max(0) as usize,
                xim::CaretDirection::LineStart => 0,
                xim::CaretDirection::LineEnd => len,
                _ => return Ok(()),
            };
            *position = caret.min(len) as i32;
            self.publish_preedit(caret);
        }
        Ok(())
    }

    fn handle_preedit_done(
        &mut self,
        _client: &mut C,
        input_method_id: u16,
        input_context_id: u16,
    ) -> Result<(), ClientError> {
        if self.current(input_method_id, input_context_id) && !self.preedit.is_empty() {
            self.preedit.clear();
            self.last_callback_event = Some(XimCallbackEvent::XimPreeditEvent(
                self.window,
                String::new(),
                0,
            ));
        }
        Ok(())
    }
}
