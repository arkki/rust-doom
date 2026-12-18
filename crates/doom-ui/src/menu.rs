//! The menu stack: a port of `m_menu.c`'s `M_Responder` navigation core.
//!
//! Works purely on scripted `Event`s; the shell layer maps the emitted
//! `MenuEvent`s to sounds, submenu pushes and game commands. The vanilla
//! item `status` values map onto `ItemKind`: −1 disabled (skipped by the
//! arrows), 1 command (Enter fires `routine(itemOn)`), 2 slider
//! (left/right nudge; Enter nudges right).

use doom_core::input::Event;
use doom_core::keys;
use std::collections::HashMap;

/// An item's behaviour, standing in for the vanilla `status`/`routine`
/// pair: the routine lives with the shell; the menu carries the action
/// id so the state machine stays pure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    /// Vanilla `status == -1`: the arrows skip this item.
    Disabled,
    /// Vanilla `status == 1`: Enter fires `routine(itemOn)`.
    Command { action: u16 },
    /// Vanilla `status == 2`: left/right/Enter adjust the value.
    Slider { value: i32, min: i32, max: i32 },
    /// A row that enters a registered submenu on confirm
    /// (`M_SetupNextMenu`).
    SubMenu { id: u16 },
}

/// One menu row: `menuitem_t` (the name rides along for the shell's
/// drawing; the state machine never reads it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    /// Vanilla `alphaKey`: a letter that jumps straight to this item.
    pub alpha_key: Option<char>,
    pub name: String,
    pub kind: ItemKind,
}

impl MenuItem {
    fn named(alpha_key: Option<char>, name: &str, kind: ItemKind) -> MenuItem {
        MenuItem {
            alpha_key,
            name: name.to_string(),
            kind,
        }
    }

    pub fn command(name: &str, action: u16) -> MenuItem {
        MenuItem::named(None, name, ItemKind::Command { action })
    }

    pub fn slider(name: &str, value: i32, min: i32, max: i32) -> MenuItem {
        MenuItem::named(None, name, ItemKind::Slider { value, min, max })
    }

    pub fn submenu(name: &str, id: u16) -> MenuItem {
        MenuItem::named(None, name, ItemKind::SubMenu { id })
    }

    pub fn disabled(name: &str) -> MenuItem {
        MenuItem::named(None, name, ItemKind::Disabled)
    }

    /// Sets the vanilla `alphaKey` (a fast-jump letter).
    pub fn with_alpha_key(mut self, ch: char) -> MenuItem {
        self.alpha_key = Some(ch);
        self
    }
}

/// A menu definition: `menu_t`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Menu {
    pub items: Vec<MenuItem>,
    /// The current selection (`itemOn`).
    pub item_on: usize,
    /// Vanilla `lastOn`: where Backspace returns to.
    pub last_on: usize,
}

impl Menu {
    pub fn new(items: Vec<MenuItem>) -> Menu {
        Menu {
            items,
            item_on: 0,
            last_on: 0,
        }
    }
}

/// An outcome the shell must react to (sounds and side effects live
/// there, not in the state machine).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEvent {
    /// `routine(itemOn)` for a command item.
    CommandFired { index: usize, action: u16 },
    /// A slider moved.
    SliderChanged { index: usize, value: i32 },
    /// A submenu definition was entered.
    Pushed { id: u16 },
    /// Backspace popped to the previous menu.
    Popped,
    /// The activate key cleared the menus (`M_ClearMenus`).
    Closed,
}

/// The menu stack: `menuactive`/`currentMenu`/`itemOn` as a stack. The
/// root is implicit; submenus are registered definitions entered by
/// confirm (`M_SetupNextMenu`) and left by backspace (`M_Back`).
#[derive(Debug, Clone, Default)]
pub struct MenuStack {
    root: Menu,
    /// Registered submenu definitions by id.
    submenus: HashMap<u16, Menu>,
    /// The pushed chain: (id, definition).
    stack: Vec<(u16, Menu)>,
    active: bool,
    events: Vec<MenuEvent>,
}

impl MenuStack {
    /// Builds the stack with the root definition.
    pub fn new(root: Menu) -> MenuStack {
        MenuStack {
            root,
            submenus: HashMap::new(),
            stack: Vec::new(),
            active: false,
            events: Vec::new(),
        }
    }

    /// Registers a submenu definition for `SubMenu { id }` items.
    pub fn add_submenu(&mut self, id: u16, menu: Menu) {
        self.submenus.insert(id, menu);
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// The current selection (`itemOn`).
    pub fn item_on(&self) -> usize {
        self.current().item_on
    }

    /// The id of the current submenu, `None` at the root.
    pub fn menu_id(&self) -> Option<u16> {
        self.stack.last().map(|(id, _)| *id)
    }

    fn current(&self) -> &Menu {
        self.stack
            .last()
            .map(|(_, menu)| menu)
            .unwrap_or(&self.root)
    }

    fn current_mut(&mut self) -> &mut Menu {
        self.stack
            .last_mut()
            .map(|(_, menu)| menu)
            .unwrap_or(&mut self.root)
    }

    /// Port of `M_Responder`'s navigation core: returns `true` when the
    /// event was consumed. Mouse/joystick menu navigation and the
    /// quick-key shortcuts (save/load/help/screenshot) arrive with
    /// their slices.
    pub fn handle(&mut self, event: &Event) -> bool {
        let (key, ascii) = match event {
            Event::KeyDown { key, ascii } => (*key, *ascii),
            _ => return false,
        };
        if !self.active {
            // Vanilla `key_menu_activate` (default Escape).
            if key == keys::KEY_ESCAPE {
                self.active = true;
                return true;
            }
            return false;
        }
        match key {
            keys::KEY_DOWNARROW => self.move_selection(1),
            keys::KEY_UPARROW => self.move_selection(-1),
            keys::KEY_LEFTARROW => self.nudge(-1),
            keys::KEY_RIGHTARROW => self.nudge(1),
            keys::KEY_ENTER => {
                let (index, kind) = {
                    let menu = self.current();
                    (menu.item_on, menu.items[menu.item_on].kind.clone())
                };
                match kind {
                    ItemKind::Command { action } => {
                        let menu = self.current_mut();
                        menu.last_on = menu.item_on;
                        self.events.push(MenuEvent::CommandFired { index, action });
                    }
                    ItemKind::Slider { .. } => self.nudge(1),
                    ItemKind::SubMenu { id } => self.enter_submenu(index, id),
                    ItemKind::Disabled => {}
                }
            }
            keys::KEY_ESCAPE => {
                // Vanilla activate: clear the menus.
                let menu = self.current_mut();
                menu.last_on = menu.item_on;
                self.active = false;
                self.stack.clear();
                self.events.push(MenuEvent::Closed);
            }
            keys::KEY_BACKSPACE => {
                // Vanilla back: pop to the previous menu, restoring its
                // last selection.
                if self.stack.pop().is_some() {
                    self.events.push(MenuEvent::Popped);
                    let last_on = self.current().last_on;
                    self.current_mut().item_on = last_on;
                }
            }
            _ => {
                // The vanilla letter-jump loop: scan forward for the
                // next item whose alphaKey matches.
                if let Some(ch) = ascii {
                    self.jump_to_letter(ch);
                }
            }
        }
        true
    }

    /// `do { itemOn += dir } while (status == -1)`, wrapping. A
    /// guard breaks if every item is disabled (the vanilla loop would
    /// spin forever).
    fn move_selection(&mut self, dir: i32) {
        let menu = self.current_mut();
        if menu.items.is_empty() {
            return;
        }
        let len = menu.items.len();
        for _ in 0..len {
            if dir > 0 {
                if menu.item_on + 1 > len - 1 {
                    menu.item_on = 0;
                } else {
                    menu.item_on += 1;
                }
            } else if menu.item_on == 0 {
                menu.item_on = len - 1;
            } else {
                menu.item_on -= 1;
            }
            if menu.items[menu.item_on].kind != ItemKind::Disabled {
                break;
            }
        }
    }

    /// Vanilla status-2 left/right: nudge the slider, clamped.
    fn nudge(&mut self, dir: i32) {
        let (index, kind) = {
            let menu = self.current();
            (menu.item_on, menu.items[menu.item_on].kind.clone())
        };
        if let ItemKind::Slider { value, min, max } = kind {
            let value = (value + dir).clamp(min, max);
            if let ItemKind::Slider { value: slot, .. } = &mut self.current_mut().items[index].kind
            {
                *slot = value;
            }
            self.events.push(MenuEvent::SliderChanged { index, value });
        }
    }

    /// Vanilla forward on a submenu row: remember the spot and enter
    /// the registered definition.
    fn enter_submenu(&mut self, index: usize, id: u16) {
        if let Some(mut definition) = self.submenus.get(&id).cloned() {
            let menu = self.current_mut();
            menu.last_on = menu.item_on;
            definition.item_on = 0;
            self.stack.push((id, definition));
            self.events.push(MenuEvent::Pushed { id });
        }
        let _ = index;
    }

    /// The vanilla letter-jump loop: scan forward from the selection
    /// for the next item whose alphaKey matches.
    fn jump_to_letter(&mut self, ch: char) {
        let want = ch.to_ascii_uppercase();
        let menu = self.current();
        for offset in 1..menu.items.len() {
            let index = (menu.item_on + offset) % menu.items.len();
            if menu.items[index]
                .alpha_key
                .is_some_and(|k| k.to_ascii_uppercase() == want)
            {
                self.current_mut().item_on = index;
                return;
            }
        }
    }

    /// Drains the emitted events.
    pub fn take_events(&mut self) -> Vec<MenuEvent> {
        std::mem::take(&mut self.events)
    }
}
