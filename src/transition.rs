use std::time::{Duration, Instant};

use smithay_client_toolkit::{
    reexports::{
        calloop::timer::{TimeoutAction, Timer},
        client::QueueHandle,
    },
    shell::{wlr_layer::Anchor, WaylandSurface},
};

use crate::{
    app::Coral,
    ui::{
        motion::{self, STATE},
        theme::{self, Theme},
    },
};

const FADE: Duration = motion::ROLL;
const SLIDE: Duration = Duration::from_millis(280);
const FRAME: Duration = Duration::from_millis(8);

#[derive(Clone, Copy)]
pub struct Transition {
    from: Theme,
    to: Theme,
    faded: Instant,
    edge: Anchor,
    slid: Option<Instant>,
}

fn part(since: Instant, length: Duration) -> f32 {
    (since.elapsed().as_secs_f32() / length.as_secs_f32()).min(1.0)
}

// Speeds up on the way out and slows down on the way in.
fn away(slide: f32) -> f32 {
    let out = 1.0 - (2.0 * slide - 1.0).abs();
    if slide < 0.5 {
        out * out
    } else {
        1.0 - (1.0 - out) * (1.0 - out)
    }
}

impl Coral {
    pub fn restyle(&mut self, qh: &QueueHandle<Self>, theme: Theme, edge: Anchor) {
        if motion::reduced() {
            self.transition = None;
            self.theme = theme;
            self.switch_edge(qh, edge);
            self.hide_bars(0);
            return;
        }
        let now = Instant::now();
        let running = self.transition;
        let moving = edge != self.edge;
        let slid = match running.and_then(|running| running.slid) {
            Some(since) if moving && part(since, SLIDE) >= 0.5 => Some(now),
            Some(since) => Some(since),
            None => moving.then_some(now),
        };
        self.transition = Some(Transition {
            from: self.theme,
            to: theme,
            faded: now,
            edge,
            slid,
        });
        if running.is_some() {
            return;
        }
        let qh = qh.clone();
        let added = self
            .handle
            .insert_source(Timer::immediate(), move |_, _, coral| {
                if coral.step_transition(&qh) {
                    TimeoutAction::ToDuration(FRAME)
                } else {
                    TimeoutAction::Drop
                }
            });
        if let Err(error) = added {
            eprintln!("coral: could not animate: {error}");
            self.transition = None;
            self.theme = theme;
        }
    }

    fn step_transition(&mut self, qh: &QueueHandle<Self>) -> bool {
        let Some(transition) = self.transition else {
            return false;
        };
        let fade = part(transition.faded, FADE);
        self.theme = transition.from.blend(&transition.to, STATE.ease(fade));
        let slide = transition.slid.map_or(1.0, |since| part(since, SLIDE));
        if transition.slid.is_some() {
            if slide >= 0.5 {
                self.switch_edge(qh, transition.edge);
            }
            self.hide_bars((away(slide) * theme::BAR_HEIGHT as f32).round() as i32);
        }
        // Redrawing every step of a plain slide is what made it stutter.
        if transition.from != transition.to {
            for index in 0..self.bars.len() {
                self.draw(qh, index);
            }
            self.draw_settings(qh);
        } else {
            for bar in &self.bars {
                bar.layer.commit();
            }
        }
        let running = fade < 1.0 || slide < 1.0;
        if !running {
            self.transition = None;
            self.assets.icons.forget_tinted();
        }
        running
    }

    fn switch_edge(&mut self, qh: &QueueHandle<Self>, edge: Anchor) {
        if self.edge == edge {
            return;
        }
        self.edge = edge;
        for bar in &self.bars {
            bar.layer.set_anchor(edge | Anchor::LEFT | Anchor::RIGHT);
        }
        self.move_toast(qh);
        self.move_osds(qh);
    }

    fn hide_bars(&self, hidden: i32) {
        let (top, bottom) = if self.edge == Anchor::TOP {
            (-hidden, 0)
        } else {
            (0, -hidden)
        };
        for bar in &self.bars {
            bar.layer.set_margin(top, 0, bottom, 0);
            bar.layer
                .set_exclusive_zone(theme::BAR_HEIGHT as i32 + hidden);
        }
    }
}
