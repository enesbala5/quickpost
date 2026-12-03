//! Native, single-play posting and scheduling receipts.

use std::{
    f32::consts::{FRAC_PI_2, TAU},
    time::Duration,
};

use gpui::{
    Bounds, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Point, Styled, Window, canvas,
    div, fill, point, px, rgb, size,
};

const INK: u32 = 0xaaa9a1;
const CAPTION: u32 = 0x96958f;
const WIDTH: f32 = 3.7;
const REVEAL: Duration = Duration::from_millis(400);
const HOLD_END: Duration = Duration::from_millis(2400);
pub const DURATION: Duration = Duration::from_millis(2680);
pub const REDUCED_DURATION: Duration = Duration::from_secs(2);

fn progress(elapsed: Duration, reduced: bool) -> (f32, f32) {
    if reduced {
        return (1., 1.);
    }
    let reveal = (elapsed.as_secs_f32() / REVEAL.as_secs_f32()).min(1.);
    let fade = elapsed.saturating_sub(HOLD_END).as_secs_f32() / (DURATION - HOLD_END).as_secs_f32();
    (reveal, (1. - fade).max(0.))
}

/// Draw a centered check or clock, with one visible, textual result label.
/// The composer owns the timer and asynchronously closes the window after the hold/fade.
pub fn receipt(
    label: String,
    scheduled: bool,
    elapsed: Duration,
    reduced: bool,
) -> impl IntoElement {
    let (reveal, opacity) = progress(elapsed, reduced);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .opacity(opacity)
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    if opacity == 0. {
                        return;
                    }
                    let center = point(
                        bounds.origin.x + bounds.size.width / 2.,
                        bounds.origin.y + bounds.size.height / 2.,
                    );
                    if scheduled {
                        const SPLIT: f32 = 0.73;
                        // A softly irregular ring; start at twelve o'clock and then draw the hands.
                        let ring = std::array::from_fn::<_, 45, _>(|i| {
                            let theta = -FRAC_PI_2 + TAU * i as f32 / 44.;
                            let wobble = 0.37 * (theta * 3.).sin() + 0.28 * (theta * 5.).cos();
                            ((14.6 + wobble) * theta.cos(), (14.2 + wobble) * theta.sin())
                        });
                        stroke(window, center, &ring, (reveal / SPLIT).min(1.));
                        stroke(
                            window,
                            center,
                            &[(0., -7.), (-0.35, 0.1), (6.5, 4.4)],
                            ((reveal - SPLIT) / (1. - SPLIT)).max(0.),
                        );
                    } else {
                        stroke(
                            window,
                            center,
                            &[(-14., 0.4), (-6.1, 7.8), (-2.2, 4.2), (11.3, -8.6)],
                            reveal,
                        );
                    }
                },
            )
            .w(px(48.))
            .h(px(40.)),
        )
        .child(div().text_color(rgb(CAPTION)).text_sm().child(label))
}

fn stroke(window: &mut Window, center: Point<Pixels>, points: &[(f32, f32)], progress: f32) {
    if progress <= 0. {
        return;
    }
    let length = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).hypot(p.1 - q.1);
    let locate = |p: (f32, f32)| point(center.x + px(p.0), center.y + px(p.1));
    let mut remaining: f32 = points
        .windows(2)
        .map(|edge| length(edge[0], edge[1]))
        .sum::<f32>()
        * progress;
    let mut path = PathBuilder::stroke(px(WIDTH));
    let start = locate(points[0]);
    let mut tip = start;
    path.move_to(start);
    for edge in points.windows(2) {
        let (p, q) = (edge[0], edge[1]);
        let span = length(p, q);
        if span == 0. {
            continue;
        }
        let f = (remaining / span).min(1.);
        tip = locate((p.0 + (q.0 - p.0) * f, p.1 + (q.1 - p.1) * f));
        path.line_to(tip);
        remaining -= span;
        if remaining <= 0. {
            break;
        }
    }
    let Ok(path) = path.build() else {
        return;
    };
    let ink = Hsla::from(rgb(INK));
    window.paint_path(path, ink);
    // GPUI's stroke convenience API defaults to butt caps. Native round quads
    // give both the fixed start point and the advancing tip a round ink finish.
    for cap in [start, tip] {
        let radius = px(WIDTH / 2.);
        let origin = point(cap.x - radius, cap.y - radius);
        let bounds = Bounds::new(origin, size(px(WIDTH), px(WIDTH)));
        window.paint_quad(fill(bounds, ink).corner_radii(radius));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phases_and_reduced_motion() {
        let halfway = Duration::from_millis(200);
        assert_eq!(progress(halfway, false), (0.5, 1.));
        assert_eq!(progress(HOLD_END, false), (1., 1.));
        assert_eq!(progress(DURATION, false), (1., 0.));
        assert_eq!(progress(Duration::ZERO, true), (1., 1.));
        assert_eq!(progress(DURATION, true), (1., 1.));
    }
}
