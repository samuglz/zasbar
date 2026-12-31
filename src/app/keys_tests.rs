//! Qué hace cada tecla en cada panel: el reparto vive en `ui/app.slint`.

use super::{Actions, ColorPanel, Dialog, Tiler, Ui};
use slint::{
    platform::{Key, WindowEvent},
    ComponentHandle, SharedString,
};
use std::{cell::RefCell, rc::Rc};

type Seen = Rc<RefCell<Vec<String>>>;

/// La ventana sin pantalla, apuntando todo lo que las teclas piden.
fn window() -> (Ui, Seen) {
    i_slint_backend_testing::init_no_event_loop();
    let ui = Ui::new().unwrap();
    let seen = Seen::default();
    let note = |seen: &Seen| {
        let seen = seen.clone();
        move |what: &str| seen.borrow_mut().push(what.into())
    };
    let n = note(&seen);
    ui.global::<Tiler>().on_press(move |key| n(&key));
    let n = note(&seen);
    ui.global::<Tiler>().on_menu(move || n("menu"));
    let n = note(&seen);
    ui.on_dismiss(move || n("dismiss"));
    let n = note(&seen);
    ui.on_open_menu(move |_| n("open-menu"));
    let n = note(&seen);
    ui.on_action_shortcut(move |key| n(&key));
    let n = note(&seen);
    ui.on_open_settings(move || n("settings"));
    ui.show().unwrap();
    (ui, seen)
}

/// Pulsa una tecla con sus modificadoras y devuelve lo que se ha pedido.
fn press(ui: &Ui, seen: &Seen, held: &[Key], key: impl Into<SharedString>) -> Vec<String> {
    let send = |event| ui.window().dispatch_event(event);
    for &k in held {
        send(WindowEvent::KeyPressed { text: k.into() });
    }
    let key = key.into();
    send(WindowEvent::KeyPressed { text: key.clone() });
    send(WindowEvent::KeyReleased { text: key });
    for &k in held {
        send(WindowEvent::KeyReleased { text: k.into() });
    }
    seen.take()
}

#[test]
fn en_el_buscador() {
    let (ui, seen) = window();
    assert_eq!(press(&ui, &seen, &[], Key::Escape), ["dismiss"]);
    assert_eq!(press(&ui, &seen, &[Key::Control], "k"), ["open-menu"]);
    assert_eq!(press(&ui, &seen, &[Key::Shift], Key::Delete), ["delete"]);
    assert_eq!(press(&ui, &seen, &[Key::Control], ","), ["settings"]);
}

#[test]
fn en_el_panel_de_ventanas() {
    let (ui, seen) = window();
    let tiler = ui.global::<Tiler>();
    tiler.set_open(true);
    ui.invoke_focus_keys();
    assert_eq!(press(&ui, &seen, &[Key::Control], Key::Tab), ["next-window"]);
    assert_eq!(press(&ui, &seen, &[Key::Control, Key::Shift], Key::Tab), ["previous-window"]);
    assert_eq!(press(&ui, &seen, &[], Key::Tab), ["next"]);
    assert_eq!(press(&ui, &seen, &[], Key::LeftArrow), ["left"]);
    assert_eq!(press(&ui, &seen, &[Key::Control], "k"), ["menu"]);
    assert!(press(&ui, &seen, &[Key::Control], "a").is_empty());
    // Con la lista de ventanas abierta, Esc solo cierra la lista.
    tiler.set_switching(true);
    assert!(press(&ui, &seen, &[], Key::Escape).is_empty());
    assert!(!tiler.get_switching());
    assert_eq!(press(&ui, &seen, &[], Key::Escape), ["dismiss"]);
}

#[test]
fn en_el_selector_de_color() {
    let (ui, seen) = window();
    let panel = ui.global::<ColorPanel>();
    let copied = seen.clone();
    panel.on_copy(move |n| copied.borrow_mut().push(n.to_string()));
    panel.set_open(true);
    panel.set_saturation(0.5);
    panel.set_hue(100.0);
    ui.invoke_focus_keys();
    press(&ui, &seen, &[Key::Shift], Key::RightArrow);
    assert!((panel.get_saturation() - 0.6).abs() < 1e-4);
    press(&ui, &seen, &[Key::Control], Key::LeftArrow);
    assert_eq!(panel.get_hue(), 99.0);
    assert_eq!(press(&ui, &seen, &[], "3"), ["2"]);
    assert_eq!(press(&ui, &seen, &[], Key::Escape), ["dismiss"]);
}

#[test]
fn esc_cierra_primero_lo_que_esta_encima() {
    let (ui, seen) = window();
    ui.global::<Dialog>().set_open(true);
    assert!(press(&ui, &seen, &[], Key::Escape).is_empty());
    assert!(!ui.global::<Dialog>().get_open());

    ui.global::<Actions>().set_open(true);
    assert!(press(&ui, &seen, &[], Key::Escape).is_empty());
    assert!(!ui.global::<Actions>().get_open());

    assert_eq!(press(&ui, &seen, &[], Key::Escape), ["dismiss"]);
}
