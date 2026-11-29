use super::*;

impl Whiteboard {
    pub fn start_presenting(&mut self, cx: &mut Context<Self>) {
        self.end_preview();
        self.finish_editing();
        self.cancel_drag();
        let frames = self.doc().frames();
        if frames.is_empty() {
            self.show_toast("Add frames first (Frame tool, S) — each frame is a slide", cx);
            return;
        }
        self.menu = None;
        let start = self.selected.iter().find_map(|id| frames.iter().position(|f| f == id)).unwrap_or(0);
        self.selected.clear();
        self.present = Some(Present { frames, index: start, saved: self.view(), fitted_for: self.viewport });
        self.go_to_slide(start as isize, false, cx);
    }

    pub fn stop_presenting(&mut self) {
        if let Some(p) = self.present.take() {
            self.anim_seq += 1;
            let d = self.doc_mut();
            d.pan = p.saved.pan;
            d.zoom = p.saved.zoom;
            self.dirty = true;
        }
    }

    pub(crate) fn slide_view(&self, id: u64) -> Option<View> {
        let r = self.get(id)?.bounds();
        let s = r.size();
        let zoom = (self.viewport.x / s.x.max(1.0)).min(self.viewport.y / s.y.max(1.0)) * 0.96;
        let zoom = zoom.clamp(0.05, 30.0);
        Some(View { zoom, pan: self.viewport * (0.5 / zoom) - r.center() })
    }

    pub fn go_to_slide(&mut self, i: isize, animate: bool, cx: &mut Context<Self>) {
        let Some(p) = &mut self.present else { return };
        let i = i.clamp(0, p.frames.len() as isize - 1) as usize;
        p.index = i;
        p.fitted_for = self.viewport;
        let id = p.frames[i];
        let Some(target) = self.slide_view(id) else { return };
        if !animate {
            self.anim_seq += 1;
            let d = self.doc_mut();
            d.pan = target.pan;
            d.zoom = target.zoom;
            cx.notify();
            return;
        }
        self.anim_seq += 1;
        let seq = self.anim_seq;
        let from = self.view();
        let vp = self.viewport;
        cx.spawn(async move |this, cx| {
            let steps = 14;
            let (c0, c1) = (from.to_world(vp * 0.5), target.to_world(vp * 0.5));
            let (z0, z1) = (from.zoom.ln(), target.zoom.ln());
            for k in 1..=steps {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let t = k as f32 / steps as f32;
                let e = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 };
                let zoom = (z0 + (z1 - z0) * e).exp();
                let c = c0.lerp(c1, e);
                let ok = this.update(cx, |this, cx| {
                    if this.anim_seq != seq || this.present.is_none() {
                        return false;
                    }
                    let d = this.doc_mut();
                    d.zoom = zoom;
                    d.pan = vp * (0.5 / zoom) - c;
                    cx.notify();
                    true
                });
                if !matches!(ok, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn refit_slide(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = &self.present {
            if (p.fitted_for - self.viewport).len() > 0.5 {
                let i = p.index as isize;
                self.go_to_slide(i, false, cx);
            }
        }
    }
}
