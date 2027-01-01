use std::time::{Duration, Instant};

use resvg::tiny_skia::{Pixmap, PixmapMut, PixmapPaint, Transform};

use crate::{
    services::session::Action,
    ui::{
        icon::Icon,
        layout::{label, Element},
        motion::Tween,
        popup::Popup,
        state::Fade,
        theme::Theme,
        Assets,
    },
};

pub enum Target {
    App(usize),
    Power(Vec<Action>),
    Confirm(Action),
}

const CONFIRM: usize = 1;
const CANCEL: usize = 2;
const SETTLE: Duration = Duration::from_millis(400);

pub enum Choice {
    Nothing,
    Cancel,
    Launch(usize),
    Pin(usize),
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

fn action_row(action: Action, asks_first: bool) -> Element {
    let icon = match action {
        Action::LogOut => Icon::SignOut,
        Action::Restart => Icon::Restart,
        Action::ShutDown => Icon::Power,
        Action::Suspend => Icon::Moon,
    };
    let name = if asks_first {
        format!("{}…", action.name())
    } else {
        action.name().into()
    };
    Element::Row(vec![Element::SmallIcon(icon), label(&name)])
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

    pub fn app(result: usize, pinned: bool, assets: &mut Assets) -> Self {
        let pin = if pinned {
            "Unpin from taskbar"
        } else {
            "Pin to taskbar"
        };
        let rows = vec![label("Open"), label(pin)];
        Self::new(rows, Target::App(result), -1.0, assets)
    }

    pub fn power(actions: Vec<Action>, assets: &mut Assets) -> Self {
        let rows = actions
            .iter()
            .map(|&action| action_row(action, action.ends_session()))
            .collect();
        let destructive: Vec<_> = actions.iter().map(|action| action.ends_session()).collect();
        let mut menu = Self::new(rows, Target::Power(actions), 1.0, assets);
        for (item, destroys) in menu.popup.items.iter_mut().zip(destructive) {
            item.danger = Fade::at(destroys);
        }
        menu
    }

    pub fn confirm(action: Action, keyed: bool, assets: &mut Assets) -> Self {
        let question = format!("{}?", action.name());
        let rows = vec![label(&question), action_row(action, false), label("Cancel")];
        let mut menu = Self::new(rows, Target::Confirm(action), 1.0, assets);
        menu.popup.items[0].state.disabled = true;
        menu.popup.items[0].state.readable = true;
        menu.popup.items[CONFIRM].danger = Fade::at(true);
        if keyed {
            menu.popup.set_focus(Some(CANCEL));
        }
        menu
    }

    pub fn hasty(&self) -> bool {
        matches!(self.target, Target::Confirm(_)) && self.opened.elapsed() < SETTLE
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
