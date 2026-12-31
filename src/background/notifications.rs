use std::{collections::HashMap, time::Instant};
use zbus::{block_on, Proxy, Variant};

pub struct Notifier {
    pub proxy: Option<Proxy<'static>>,
    pub ids: HashMap<&'static str, (u32, Instant)>,
}

impl Notifier {
    pub fn show(&mut self, key: &'static str, title: &str, body: &str) {
        self.send(key, title, body, false);
    }

    pub fn send(&mut self, key: &'static str, title: &str, body: &str, urgent: bool) {
        println!("{title}: {body}");
        let Some(p) = &self.proxy else { return };
        let old = self.ids.get(key).map_or(0, |i| i.0);
        let hints: HashMap<&str, Variant> = if urgent {
            [("urgency", Variant::from(2u8))].into()
        } else {
            HashMap::new()
        };
        let r: zbus::Result<u32> = block_on(p.call(
            "Notify",
            &(
                "Jejeg",
                old,
                "",
                title,
                body,
                Vec::<&str>::new(),
                hints,
                -1i32,
            ),
        ));
        match r {
            Ok(id) => {
                self.ids.insert(key, (id, Instant::now()));
            }
            Err(e) => eprintln!("notification failed: {e}"),
        }
    }
    pub fn close(&mut self, key: &'static str) {
        if let (Some(p), Some((id, _))) = (&self.proxy, self.ids.remove(key)) {
            let _: zbus::Result<()> = block_on(p.call("CloseNotification", &(id,)));
        }
    }
    pub fn close_after(&mut self, key: &'static str, secs: u64) {
        if self
            .ids
            .get(key)
            .is_some_and(|i| i.1.elapsed().as_secs() >= secs)
        {
            self.close(key);
        }
    }
}
