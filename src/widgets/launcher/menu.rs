//! The launcher's menus: an app's, the power options and the question before
//! one that ends the session.

use std::time::Instant;

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use crate::{
    services::session::Action,
    ui::{
        icon::Icon,
        layout::{label, Element},
        motion::Tween,
        popup::{Key, Popup},
        theme::Theme,
        Assets,
    },
};

/// What a menu's items act on.
pub enum Target {
    /// Open and pin, for the app at this place in the results.
    App(usize),
    Power(Vec<Action>),
    Confirm(Action),
}

/// Where the confirmation's items are.
const CANCEL: usize = 1;
const CONFIRM: usize = 2;

pub enum Choice {
    Nothing,
    Cancel,
    Launch(usize),
    Pin(usize),
    /// Ask before running it.
    Ask(Action),
    Run(Action),
}

impl Target {
    pub fn choice(&self, item: usize) -> Choice {
        match self {
            Target::App(result) if item == 0 => Choice::Launch(*result),
            Target::App(result) => Choice::Pin(*result),
            Target::Power(actions) => match actions[item] {
                action if action.ends_session() => Choice::Ask(action),
                action => Choice::Run(action),
            },
            Target::Confirm(action) if item == CONFIRM => Choice::Run(*action),
            Target::Confirm(_) if item == CANCEL => Choice::Cancel,
            Target::Confirm(_) => Choice::Nothing,
        }
    }
}

fn action_row(action: Action) -> Element {
    let icon = match action {
        Action::LogOut => Icon::SignOut,
        Action::Restart => Icon::Restart,
        Action::ShutDown => Icon::Power,
        Action::Suspend => Icon::Moon,
    };
    Element::Row(vec![Element::SmallIcon(icon), label(action.name())])
}

pub struct Menu {
    pub popup: Popup,
    pub x: u32,
    pub y: u32,
    pub target: Target,
    pub appear: Tween,
    /// The way it slides in from: 1 is below, -1 above.
    toward: f32,
}

impl Menu {
    fn new(rows: Vec<Element>, target: Target, toward: f32, assets: &mut Assets) -> Self {
        let mut popup = Popup::new(rows, assets);
        for item in &mut popup.items {
            item.left = true;
        }
        Self {
            popup,
            x: 0,
            y: 0,
            target,
            appear: Tween::appear(Instant::now()),
            toward,
        }
    }

    /// Drops down from the pointer or a row.
    pub fn app(result: usize, pinned: bool, assets: &mut Assets) -> Self {
        let pin = if pinned {
            "Unpin from taskbar"
        } else {
            "Pin to taskbar"
        };
        let rows = vec![label("Open"), label(pin)];
        Self::new(rows, Target::App(result), -1.0, assets)
    }

    /// Rises from the power button.
    pub fn power(actions: Vec<Action>, assets: &mut Assets) -> Self {
        let rows = actions.iter().copied().map(action_row).collect();
        Self::new(rows, Target::Power(actions), 1.0, assets)
    }

    /// Takes the power menu's place. The answer that acts is last, where
    /// only Suspend was, so a double-click cannot confirm.
    pub fn confirm(action: Action, keyed: bool, assets: &mut Assets) -> Self {
        let question = format!("{}?", action.name());
        let rows = vec![label(&question), label("Cancel"), action_row(action)];
        let mut menu = Self::new(rows, Target::Confirm(action), 1.0, assets);
        menu.popup.items[0].state.disabled = true;
        if keyed {
            // Start on Cancel.
            for _ in 0..=CANCEL {
                menu.popup.key(Key::Next);
            }
        }
        menu
    }

    pub fn animating(&self, now: Instant) -> bool {
        self.popup.animating(now) || self.appear.animating(now)
    }

    pub fn paint(
        &self,
        canvas: &mut PixmapMut,
        theme: &Theme,
        assets: &mut Assets,
        scale: u32,
        now: Instant,
    ) {
        let appear = self.appear.value(now);
        if appear <= 0.0 {
            return;
        }
        let (width, height) = self.popup.size();
        let Some(mut layer) = Pixmap::new(width * scale, height * scale) else {
            return;
        };
        self.popup.paint(
            &mut layer.as_mut(),
            theme,
            assets,
            scale,
            now,
            appear,
            self.toward,
        );
        canvas.draw_pixmap(
            (self.x * scale) as i32,
            (self.y * scale) as i32,
            layer.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
}
