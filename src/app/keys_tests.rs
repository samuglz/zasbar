//! Qué hace cada tecla en cada panel: el reparto vive en `ui/app.slint`.

use super::{Actions, ColorPanel, Dialog, Page, Tiler, Ui};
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

#[test]
fn en_la_bienvenida_se_llega_a_los_botones() {
    let (ui, seen) = window();
    let state = ui.global::<super::SettingsState>();
    let recorded = seen.clone();
    state.on_record(move |target| recorded.borrow_mut().push(format!("record {target}")));
    state.set_welcome(true);
    ui.invoke_focus_keys();
    press(&ui, &seen, &[], Key::Tab);
    assert_eq!(press(&ui, &seen, &[], " "), ["record 1"]);
}

#[test]
fn las_cajas_del_sistema_siguen_el_tema() {
    use slint::language::ColorScheme;
    let (ui, _) = window();
    for (light, scheme) in [(true, ColorScheme::Light), (false, ColorScheme::Dark)] {
        ui.global::<super::Theme>().set_light(light);
        slint::platform::update_timers_and_animations();
        assert_eq!(ui.global::<super::Palette>().get_color_scheme(), scheme);
    }
}

#[test]
fn cerrar_un_panel_no_olvida_de_donde_venia_el_formulario() {
    use crate::features::{apps::Apps, extensions::fields};
    let (ui, _) = window();
    let field = fields::parse(&serde_json::json!({"name": "a", "title": "A"})).unwrap();
    super::form::show(&ui, 1, vec![field], false);
    super::form::edit(0, super::form::Edit::Text("x".into()));
    super::view().back.borrow_mut().push(std::sync::Arc::new(Apps::default()));
    ui.global::<ColorPanel>().set_open(true);
    super::dismiss(&ui);
    assert!(!ui.global::<ColorPanel>().get_open());
    assert_eq!(super::view().back.borrow().len(), 1);
}

#[test]
fn en_la_ficha_de_la_tienda() {
    let (ui, seen) = window();
    let page = ui.global::<Page>();
    let turned = seen.clone();
    page.on_turn(move |by| turned.borrow_mut().push(by.to_string()));
    page.set_locked(true);
    page.set_detail(true);
    ui.invoke_focus_keys();
    // Con una sola captura las flechas no piden nada.
    page.set_shot_count(1);
    assert!(press(&ui, &seen, &[], Key::RightArrow).is_empty());
    page.set_shot_count(3);
    assert_eq!(press(&ui, &seen, &[], Key::RightArrow), ["1"]);
    assert_eq!(press(&ui, &seen, &[], Key::LeftArrow), ["-1"]);
}
