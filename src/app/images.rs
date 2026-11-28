use super::*;

impl Whiteboard {
    pub fn add_image(&mut self, d: Decoded, screen: Option<V2>, cx: &mut Context<Self>) {
        if self.preview.is_some() || self.present.is_some() || d.w == 0 || d.h == 0 {
            return;
        }
        if !self.loaded {
            self.show_toast("Your boards are still loading — add the image again in a moment", cx);
            return;
        }
        if !self.active_layer_editable() {
            self.show_toast("The active layer is hidden or locked", cx);
            return;
        }
        let file = storage::file_id(&d.url);
        if let Some(img) = render_image(&d) {
            self.images.insert(file.clone(), ImgState::Ready(img));
        }
        if !self.files.contains_key(&file) {
            self.files.insert(file.clone(), d.url.clone());
            let (id, url) = (file.clone(), d.url.clone());
            cx.spawn(async move |this, cx| {
                if !storage::save_file(&id, &url).await {
                    let _ = this.update(cx, |this, cx| this.show_toast("Couldn't store the image — use Backup all", cx));
                }
            })
            .detach();
        }
        self.finish_editing();
        let view = self.view();
        let at = view.to_world(screen.unwrap_or(self.viewport * 0.5));
        let (w, h) = (d.w as f32, d.h as f32);
        let max = self.viewport * (0.6 / view.zoom);
        let k = (max.x / w).min(max.y / h).min(1.0);
        let size = v2(w * k, h * k);
        self.settle_drag(cx);
        self.begin();
        let mut style = self.style;
        style.opacity = 1.0;
        let id = self.add(Shape::Image, vec![at - size * 0.5, at + size * 0.5], style);
        self.get_mut(id).unwrap().file = Some(file);
        self.selected = vec![id];
        self.tool = Tool::Select;
        self.commit();
        cx.notify();
    }

    pub fn load_images(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        for id in ids {
            if self.images.contains_key(&id) {
                continue;
            }
            self.images.insert(id.clone(), ImgState::Loading);
            let known = self.files.get(&id).cloned();
            cx.spawn(async move |this, cx| {
                let url = match known {
                    Some(u) => Some(u),
                    None => read_file_retrying(&id, cx).await,
                };
                let dec = match &url {
                    Some(u) => web::decode_url(u).await,
                    None => None,
                };
                let _ = this.update(cx, |this, cx| {
                    if !matches!(this.images.get(&id), Some(ImgState::Loading)) {
                        return;
                    }
                    match (dec.as_ref().and_then(render_image), url) {
                        (Some(img), Some(url)) => {
                            this.images.insert(id.clone(), ImgState::Ready(img));
                            this.files.insert(id, url);
                        }
                        (_, None) if this.files.contains_key(&id) => {
                            this.images.remove(&id);
                        }
                        _ => {
                            this.images.insert(id, ImgState::Missing);
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(crate) fn paste_images(&mut self, item: &ClipboardItem, cx: &mut Context<Self>) -> bool {
        let mut any = false;
        let at = self.cursor;
        for (i, e) in item.entries().iter().enumerate() {
            if let ClipboardEntry::Image(img) = e {
                any = true;
                let task = web::decode_bytes(&img.bytes);
                let at = at + v2(24.0 * i as f32, 24.0 * i as f32);
                cx.spawn(async move |this, cx| {
                    let d = task.await;
                    let _ = this.update(cx, |this, cx| match d {
                        Some(d) => this.add_image(d, Some(at), cx),
                        None => this.show_toast("Couldn't read the pasted image", cx),
                    });
                })
                .detach();
            }
        }
        any
    }
}

async fn read_file_retrying(id: &str, cx: &mut gpui::AsyncApp) -> Option<String> {
    for attempt in 1..=5 {
        match storage::read_file(id).await {
            Ok(found) => return found,
            Err(()) => cx.background_executor().timer(Duration::from_secs(3 * attempt)).await,
        }
    }
    None
}
