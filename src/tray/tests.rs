use super::*;

#[test]
fn transparent_padding_and_network_argb_work_for_non_square_assets() {
    let logo = image::RgbaImage::from_pixel(8, 4, image::Rgba([10, 50, 100, 210]));
    let icons = pixmaps(logo);
    assert_eq!(icons.len(), 3);
    for (icon, size) in icons.iter().zip([22, 32, 64]) {
        assert_eq!((icon.width, icon.height), (size, size));
        let size = size as usize;
        let center = (size / 2 * size + size / 2) * 4;
        assert_eq!(icon.data.len(), size * size * 4);
        assert_eq!(icon.data[0], 0);
        assert_eq!(icon.data[center..center + 4], [210, 10, 50, 100]);
    }
}

#[test]
fn pick_color_hides_the_tray_and_never_samples_the_cursor() {
    let (events, rx) = async_channel::bounded(1);
    let mut tray = Indicator {
        events,
        state: Recording::Idle,
    };
    for entry in tray.menu() {
        if let MenuItem::Standard(item) = entry
            && item.label == "屏幕取色"
        {
            (item.activate)(&mut tray);
        }
    }
    assert!(matches!(
        rx.try_recv(),
        Ok(Command::Custom(Capture {
            pick_color: true,
            gesture: true,
            pointer: Some(false),
            ..
        }))
    ));
}

#[test]
fn active_recordings_only_offer_applicable_controls() {
    use Recording::*;
    let (events, rx) = async_channel::bounded(8);
    let mut tray = Indicator {
        events,
        state: Idle,
    };
    tray.activate(0, 0);
    tray.secondary_activate(0, 0);
    assert!(matches!(rx.try_recv(), Ok(Command::Capture)));
    assert!(matches!(rx.try_recv(), Ok(Command::Pin(None))));

    for (state, expected) in [
        (Preparing, vec![Control::Discard]),
        (
            Live,
            vec![
                Control::Pause,
                Control::Stop,
                Control::Restart,
                Control::Discard,
            ],
        ),
        (
            Paused,
            vec![
                Control::Resume,
                Control::Stop,
                Control::Restart,
                Control::Discard,
            ],
        ),
        (Working, vec![]),
    ] {
        tray.state = state;
        tray.secondary_activate(0, 0);
        assert!(rx.is_empty());
        for entry in tray.menu() {
            match entry {
                MenuItem::Standard(item) if item.enabled => (item.activate)(&mut tray),
                MenuItem::Standard(_) | MenuItem::Separator => {}
                _ => panic!("unexpected submenu during recording"),
            }
        }
        for control in expected {
            assert!(matches!(rx.try_recv(), Ok(Command::Control(op)) if op == control));
        }
        assert!(rx.is_empty());
    }
}
