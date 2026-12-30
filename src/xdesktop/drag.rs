//! An optional, exact Ctrl+Shift+right-button grab, independent of the
//! keyboard bindings. Replay the click if the application is occupied.
use super::*;
use crate::{
    Capture, Command,
    document::{Pos, Rect},
};
use std::time::Duration;

fn area(a: Pos, b: Pos) -> Option<Rect> {
    let rect = Rect::from_points(a, b);
    (rect.w >= 5 && rect.h >= 5).then_some(rect)
}
fn draw(conn: &RustConnection, id: Window, r: Rect) -> Result<()> {
    let (width, height) = (r.w as u16, r.h as u16);
    let h = Rectangle {
        x: 0,
        y: 0,
        width,
        height: 2,
    };
    let v = Rectangle {
        x: 0,
        y: 2,
        width: 2,
        height: height - 4,
    };
    let edges = [
        h,
        Rectangle {
            y: r.h as i16 - 2,
            ..h
        },
        v,
        Rectangle {
            x: r.w as i16 - 2,
            ..v
        },
    ];
    conn.configure_window(
        id,
        &ConfigureWindowAux::new()
            .x(r.x)
            .y(r.y)
            .width(u32::from(width))
            .height(u32::from(height))
            .stack_mode(StackMode::ABOVE),
    )?;
    conn.shape_rectangles(
        SO::SET,
        SK::BOUNDING,
        ClipOrdering::UNSORTED,
        id,
        0,
        0,
        &edges,
    )?;
    conn.map_window(id)?;
    Ok(())
}
pub fn bind(tx: async_channel::Sender<Command>) -> Result<Hotkeys> {
    let (conn, screen) = connect()?;
    let root = conn.setup().roots[screen].root;
    let locks = Keymap::read(&conn)?.locks;
    let mut extra = locks;
    loop {
        conn.grab_button(
            false,
            root,
            EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::BUTTON_MOTION,
            GrabMode::SYNC,
            GrabMode::ASYNC,
            x11rb::NONE,
            x11rb::NONE,
            ButtonIndex::M3,
            ModMask::from(5 | extra),
        )?
        .check()
        .context("Ctrl + Shift + 右键已被其他应用占用，无法开启全局拖选")?;
        if extra == 0 {
            break;
        }
        extra = (extra - 1) & locks;
    }
    let id = conn.generate_id()?;
    conn.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT,
        id,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new()
            .background_pixel(0x0eb693)
            .override_redirect(1),
    )?
    .check()?;
    conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, id, 0, 0, &[])?
        .check()?;
    let mut anchor = None;
    listener(conn, root, "neko-pix-drag", move |event, c| {
        match event {
            Event::ButtonPress(e) if e.detail == 3 => {
                let (reply, rx) = std::sync::mpsc::sync_channel(1);
                // Never keep the pointer waiting on a blocked UI.
                let accepted = tx.try_send(Command::CanDrag(reply)).is_ok()
                    && rx.recv_timeout(Duration::from_millis(80)) == Ok(true);
                anchor = accepted.then_some((e.root_x.into(), e.root_y.into()));
                c.allow_events(
                    if accepted {
                        Allow::ASYNC_POINTER
                    } else {
                        Allow::REPLAY_POINTER
                    },
                    e.time,
                )?;
            }
            Event::MotionNotify(e) if let Some(a) = anchor => {
                if let Some(r) = area(a, (e.root_x.into(), e.root_y.into())) {
                    draw(c, id, r)?;
                } else {
                    c.unmap_window(id)?;
                }
            }
            Event::ButtonRelease(e)
                if e.detail == 3
                    && let Some(a) = anchor.take() =>
            {
                c.unmap_window(id)?.check()?;
                if let Some(r) = area(a, (e.root_x.into(), e.root_y.into())) {
                    let _ = tx.try_send(Command::Custom(Capture {
                        initial: Some(r),
                        gesture: true,
                        ..Default::default()
                    }));
                }
            }
            _ => return Ok(()),
        }
        c.flush()?;
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverse_drag_and_slop() {
        assert_eq!(
            area((742, 323), (42, 23)),
            Some(Rect::new(42, 23, 700, 300))
        );
        assert_eq!(area((10, 20), (13, 25)), None);
        assert_eq!(area((10, 25), (10, 25)), None);
    }
}
