use std::time::Instant;

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use crate::{
    services::session::Action,
    ui::{
        icon::Icon,
        layout::{action, label, Element},
        motion::{self, Tween},
        popup::Popup,
        state::{Fade, Rect},
        theme::Theme,
        Assets,
    },
};

#[derive(Clone, Copy)]
pub enum AppAction {
    Launch,
    MoveUp,
    MoveDown,
    Pin,
}

#[derive(Clone, Copy)]
pub struct Moves {
    pub up: bool,
    pub down: bool,
}

pub enum Target {
    App {
        result: usize,
        actions: Vec<AppAction>,
    },
    Power(Vec<Action>),
    Confirm(Action),
}

const CONFIRM: usize = 1;
const CANCEL: usize = 2;

pub enum Choice {
    Nothing,
    Cancel,
    Launch(usize),
    Pin(usize),
    Move { from: usize, to: usize },
    Ask(Action),
    Run(Action),
}

impl Target {
    pub fn choice(&self, item: usize) -> Choice {
        match self {
            Target::App { result, actions } => app_choice(*result, actions[item]),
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

fn app_choice(result: usize, chosen: AppAction) -> Choice {
    match chosen {
        AppAction::Launch => Choice::Launch(result),
        AppAction::MoveUp => Choice::Move {
            from: result,
            to: result - 1,
        },
        AppAction::MoveDown => Choice::Move {
            from: result,
            to: result + 1,
        },
        AppAction::Pin => Choice::Pin(result),
    }
}

fn action_row(session: Action) -> Element {
    let icon = match session {
        Action::LogOut => Icon::SignOut,
        Action::Restart => Icon::Restart,
        Action::ShutDown => Icon::Power,
        Action::Suspend => Icon::Moon,
    };
    action(icon, session.name())
}

pub struct Menu {
    pub popup: Popup,
    pub x: u32,
    pub y: u32,
    pub target: Target,
    pub appear: Tween,
    opened: Instant,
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
            opened: Instant::now(),
            toward,
        }
    }

    pub fn app(result: usize, pinned: bool, moves: Moves, assets: &mut Assets) -> Self {
        let mut rows = vec![action(Icon::App, "Open")];
        let mut actions = vec![AppAction::Launch];
        let after_open = rows.len();
        if moves.up {
            rows.push(action(Icon::Up, "Move up"));
            actions.push(AppAction::MoveUp);
        }
        if moves.down {
            rows.push(action(Icon::Down, "Move down"));
            actions.push(AppAction::MoveDown);
        }
        let pin_at = rows.len();
        rows.push(if pinned {
            action(Icon::Unpin, "Unpin")
        } else {
            action(Icon::Pin, "Pin")
        });
        actions.push(AppAction::Pin);
        let mut menu = Self::new(rows, Target::App { result, actions }, -1.0, assets);
        menu.popup.items[pin_at].warns = pinned;
        menu.popup.separate(after_open);
        if pin_at > after_open {
            menu.popup.separate(pin_at);
        }
        menu
    }

    pub fn power(actions: Vec<Action>, assets: &mut Assets) -> Self {
        let rows = actions.iter().copied().map(action_row).collect();
        let destructive: Vec<_> = actions.iter().map(|action| action.ends_session()).collect();
        let mut menu = Self::new(rows, Target::Power(actions), 1.0, assets);
        for (item, destroys) in menu.popup.items.iter_mut().zip(destructive) {
            item.warns = destroys;
        }
        menu
    }

    pub fn confirm(action: Action, keyed: bool, assets: &mut Assets) -> Self {
        let question = format!("{}?", action.name());
        let rows = vec![label(&question), action_row(action), label("Cancel")];
        let mut menu = Self::new(rows, Target::Confirm(action), 1.0, assets);
        menu.popup.items[0].state.disabled = true;
        menu.popup.items[0].state.readable = true;
        menu.popup.items[CONFIRM].danger = Fade::at(true);
        if keyed {
            menu.popup.set_focus(Some(CANCEL));
        }
        menu
    }

    pub fn covers_pointer(&self) -> bool {
        let (width, height) = self.popup.size();
        let panel = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        self.popup
            .pointer
            .is_some_and(|(x, y)| panel.contains(x, y))
    }

    pub fn hasty(&self) -> bool {
        matches!(self.target, Target::Confirm(_)) && self.opened.elapsed() < motion::SETTLE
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
