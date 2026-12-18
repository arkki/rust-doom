//! Behavioural tests for the menu stack (m_menu port).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! `M_Responder`'s navigation core: arrow keys move selection skipping
//! disabled items (status −1), left/right adjust sliders (status 2),
//! Enter fires the item's routine, Escape (activate key) closes, and
//! Backspace pops to the previous menu. The stack works purely on
//! scripted `Event`s; outcomes surface as `MenuEvent`s the shell maps
//! to sound/submenu pushes/game commands.

use doom_core::input::Event;
use doom_core::keys;
use doom_ui::menu::{Menu, MenuEvent, MenuItem, MenuStack};

fn key_down(key: u32) -> Event {
    Event::KeyDown { key, ascii: None }
}

fn root_menu() -> Menu {
    Menu::new(vec![
        MenuItem::command("New Game", 1),
        MenuItem::command("Load Game", 2),
        MenuItem::slider("Mouse Sensitivity", 5, 0, 15),
        MenuItem::disabled("Password"), // status −1: skipped by arrows
        MenuItem::submenu("Options", 7),
        MenuItem::command("Quit", 9),
    ])
}

#[test]
fn escape_opens_the_root_menu_and_is_swallowed() {
    let mut stack = MenuStack::new(root_menu());
    assert!(!stack.is_active());
    assert!(
        !stack.handle(&key_down(keys::KEY_ENTER)),
        "other keys pass through"
    );
    assert!(
        stack.handle(&key_down(keys::KEY_ESCAPE)),
        "activate is swallowed"
    );
    assert!(stack.is_active());
    assert_eq!(stack.item_on(), 0, "selection starts at the first item");
}

#[test]
fn arrows_move_selection_skipping_disabled_items() {
    let mut stack = MenuStack::new(root_menu());
    stack.handle(&key_down(keys::KEY_ESCAPE));
    // Down from 0 skips the disabled item at 3: 1, 2, 4.
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    assert_eq!(stack.item_on(), 1);
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    assert_eq!(stack.item_on(), 2);
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    assert_eq!(stack.item_on(), 4, "the disabled item is skipped");
    // Down wraps from the last item to the first.
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    assert_eq!(stack.item_on(), 0, "wraps past the last item");
    // Up from the first item wraps backwards past the disabled one.
    stack.handle(&key_down(keys::KEY_UPARROW));
    assert_eq!(stack.item_on(), 5, "wraps to the last item");
    stack.handle(&key_down(keys::KEY_UPARROW));
    assert_eq!(stack.item_on(), 4, "the disabled item is skipped backwards");
}

#[test]
fn enter_fires_the_command_and_the_event_names_the_item() {
    let mut stack = MenuStack::new(root_menu());
    stack.handle(&key_down(keys::KEY_ESCAPE));
    stack.take_events();
    stack.handle(&key_down(keys::KEY_ENTER));
    assert_eq!(
        stack.take_events(),
        vec![MenuEvent::CommandFired {
            index: 0,
            action: 1
        }],
        "the routine fires with the item index"
    );
    // A slider item does not fire a command on Enter; it nudges right
    // (vanilla `routine(1)` with the move sound).
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.take_events();
    stack.handle(&key_down(keys::KEY_ENTER));
    assert_eq!(
        stack.take_events(),
        vec![MenuEvent::SliderChanged { index: 2, value: 6 }],
        "Enter on a slider is the right-arrow nudge, not a command"
    );
}

#[test]
fn sliders_adjust_with_left_right_and_clamp() {
    let mut stack = MenuStack::new(root_menu());
    stack.handle(&key_down(keys::KEY_ESCAPE));
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    assert_eq!(stack.item_on(), 2, "on the slider");
    stack.take_events();
    // Right nudges up, left nudges down, clamping at the bounds.
    stack.handle(&key_down(keys::KEY_RIGHTARROW));
    assert_eq!(
        stack.take_events(),
        vec![MenuEvent::SliderChanged { index: 2, value: 6 }]
    );
    stack.handle(&key_down(keys::KEY_LEFTARROW));
    stack.handle(&key_down(keys::KEY_LEFTARROW));
    stack.handle(&key_down(keys::KEY_LEFTARROW));
    stack.handle(&key_down(keys::KEY_LEFTARROW));
    assert_eq!(
        stack.take_events(),
        vec![
            MenuEvent::SliderChanged { index: 2, value: 5 },
            MenuEvent::SliderChanged { index: 2, value: 4 },
            MenuEvent::SliderChanged { index: 2, value: 3 },
            MenuEvent::SliderChanged { index: 2, value: 2 },
        ]
    );
    // Arrows on a command item are swallowed but change nothing.
    stack.handle(&key_down(keys::KEY_UPARROW));
    stack.handle(&key_down(keys::KEY_RIGHTARROW));
    assert!(
        stack.take_events().is_empty(),
        "no slider event off a slider"
    );
}

#[test]
fn escape_closes_and_backspace_pops_the_submenu() {
    let mut stack = MenuStack::new(root_menu());
    stack.handle(&key_down(keys::KEY_ESCAPE));
    stack.add_submenu(7, Menu::new(vec![MenuItem::command("Volume", 1)]));
    // Backspace at the root: no prevMenu, stays active (vanilla M_Back).
    stack.handle(&key_down(keys::KEY_BACKSPACE));
    assert!(stack.is_active(), "backspace at the root changes nothing");
    // Enter the Options submenu.
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_ENTER));
    assert!(matches!(
        stack.take_events()[..],
        [MenuEvent::Pushed { id: 7 }]
    ));
    assert_eq!(stack.menu_id(), Some(7), "the submenu is current");
    assert_eq!(stack.item_on(), 0, "the submenu starts at its first item");
    // Escape inside a submenu clears the menus entirely (vanilla
    // key_menu_activate → M_ClearMenus).
    stack.handle(&key_down(keys::KEY_ESCAPE));
    assert!(matches!(stack.take_events()[..], [MenuEvent::Closed]));
    assert!(!stack.is_active());
}

#[test]
fn backspace_pops_the_submenu_and_restores_the_selection() {
    let mut stack = MenuStack::new(root_menu());
    stack.handle(&key_down(keys::KEY_ESCAPE));
    stack.add_submenu(7, Menu::new(vec![MenuItem::command("Volume", 1)]));
    // Backspace at the root: no prevMenu, stays active (vanilla M_Back).
    stack.handle(&key_down(keys::KEY_BACKSPACE));
    assert!(stack.is_active(), "backspace at the root changes nothing");
    // Enter the Options submenu.
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_ENTER));
    stack.take_events();
    assert_eq!(stack.menu_id(), Some(7));
    // Backspace pops back to the root at the remembered selection.
    stack.handle(&key_down(keys::KEY_BACKSPACE));
    assert!(matches!(stack.take_events()[..], [MenuEvent::Popped]));
    assert_eq!(stack.menu_id(), None, "back at the root");
    assert_eq!(stack.item_on(), 4, "the root remembers the last selection");
}

#[test]
fn submenu_items_need_a_registered_definition() {
    let mut stack = MenuStack::new(root_menu());
    stack.handle(&key_down(keys::KEY_ESCAPE));
    // The Options item (id 7) has no registered definition yet: Enter is
    // swallowed but nothing is pushed.
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_DOWNARROW));
    stack.handle(&key_down(keys::KEY_ENTER));
    assert!(stack.take_events().is_empty());
    assert_eq!(stack.menu_id(), None);
    // Register and confirm: it pushes.
    stack.add_submenu(7, Menu::new(vec![MenuItem::command("Volume", 1)]));
    stack.handle(&key_down(keys::KEY_ENTER));
    assert!(matches!(
        stack.take_events()[..],
        [MenuEvent::Pushed { id: 7 }]
    ));
    assert_eq!(stack.menu_id(), Some(7));
}

#[test]
fn menu_keys_are_swallowed_while_active() {
    let mut stack = MenuStack::new(root_menu());
    stack.handle(&key_down(keys::KEY_ESCAPE));
    stack.take_events();
    // Movement keys and letters are consumed by the menu (the game must
    // not see them), even when they have no menu effect.
    assert!(stack.handle(&key_down(b'w' as u32)));
    assert!(stack.handle(&key_down(keys::KEY_TAB)));
    assert!(stack.take_events().is_empty());
    // But non-key events pass through untouched.
    assert!(!stack.handle(&Event::Mouse {
        buttons: 0,
        x: 1,
        y: 0
    }));
}
