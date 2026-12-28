//! The card for a QR code in view. It says what the code asks for before
//! anything can be tapped; see `omacam_core::qr` for the rules.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib, pango};
use gtk4 as gtk;

use omacam_core::qr::{classify, visible, Payload};

/// Another code takes the card over: its buttons wait this long, so that a
/// tap meant for the old one does nothing.
const SETTLE: Duration = Duration::from_millis(600);

pub struct QrCard {
    pub root: gtk::Box,
    kind: gtk::Label,
    title: gtk::Label,
    detail: gtk::Label,
    act: gtk::Button,
    copy: gtk::Button,
    buttons: gtk::Box,
    payload: RefCell<Option<Payload>>,
    /// What the code on the card says, word for word.
    text: RefCell<Option<String>>,
    /// Counts what was shown, so that a late answer finds its own card.
    turn: Cell<u32>,
    joining: Cell<bool>,
    say: Box<dyn Fn(&str)>,
}

fn label(class: &str, lines: i32) -> gtk::Label {
    let l = gtk::Label::new(None);
    l.add_css_class(class);
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.set_wrap_mode(pango::WrapMode::Char);
    l.set_lines(lines);
    l.set_ellipsize(pango::EllipsizeMode::End);
    l
}

impl QrCard {
    /// `say` shows a message; `closed` is told that the user put the card
    /// away.
    pub fn new(say: impl Fn(&str) + 'static, closed: impl Fn() + 'static) -> Rc<QrCard> {
        let kind = label("qr-kind", 1);
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.add_css_class("close");
        close.set_tooltip_text(Some("Close"));
        close.connect_clicked(move |_| closed());
        close.set_valign(gtk::Align::Start);
        let title = label("qr-title", 3);
        let detail = label("qr-detail", 5);
        let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
        words.set_hexpand(true);
        words.append(&kind);
        words.append(&title);
        words.append(&detail);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        head.append(&words);
        head.append(&close);
        let act = gtk::Button::new();
        act.add_css_class("primary");
        let copy = gtk::Button::new();
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        buttons.set_homogeneous(true);
        buttons.set_margin_top(10);
        buttons.set_margin_end(4);
        buttons.append(&copy);
        buttons.append(&act);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 4);
        root.add_css_class("qr-card");
        root.set_visible(false);
        root.append(&head);
        root.append(&buttons);
        let card = Rc::new(QrCard {
            root,
            kind,
            title,
            detail,
            act,
            copy,
            buttons,
            payload: RefCell::new(None),
            text: RefCell::new(None),
            turn: Cell::new(0),
            joining: Cell::new(false),
            say: Box::new(say),
        });
        let c = Rc::downgrade(&card);
        card.act.connect_clicked(move |_| {
            if let Some(c) = c.upgrade() {
                c.act();
            }
        });
        let c = Rc::downgrade(&card);
        card.copy.connect_clicked(move |_| {
            if let Some(c) = c.upgrade() {
                c.copy();
            }
        });
        card
    }

    /// Joining a network: the card stays whatever the camera sees.
    pub fn is_busy(&self) -> bool {
        self.joining.get()
    }

    /// The code on the card, while there is one.
    pub fn text(&self) -> Option<String> {
        self.text.borrow().clone()
    }

    pub fn hide(&self) {
        self.text.replace(None);
        self.root.set_visible(false);
        self.payload.replace(None);
        self.turn.set(self.turn.get() + 1);
    }

    pub fn show(self: &Rc<Self>, text: &str) {
        let payload = classify(text);
        let (kind, title, detail, act, copy) = match &payload {
            Payload::Link { host, url } => (
                if url.starts_with("https:") {
                    "Link"
                } else {
                    "Link, not encrypted"
                },
                host.clone(),
                url.clone(),
                Some("Open"),
                "Copy link",
            ),
            Payload::Wifi(w) => (
                "Wi-Fi network",
                visible(&w.ssid, 64),
                w.security.label().to_string(),
                Some("Join"),
                "Copy password",
            ),
            Payload::Text(t) => ("Text", String::new(), visible(t, 600), None, "Copy"),
        };
        self.kind.set_text(kind);
        self.title.set_text(&title);
        self.title.set_visible(!title.is_empty());
        self.detail.set_text(&detail);
        self.act.set_visible(act.is_some());
        self.act.set_label(act.unwrap_or(""));
        self.copy.set_label(copy);
        let nothing = matches!(&payload, Payload::Wifi(w) if w.password.is_empty());
        self.copy.set_visible(!nothing);
        self.payload.replace(Some(payload));
        self.text.replace(Some(text.to_string()));
        self.turn.set(self.turn.get() + 1);
        self.root.set_visible(true);
        self.buttons.set_sensitive(false);
        let (c, turn) = (Rc::downgrade(self), self.turn.get());
        glib::timeout_add_local_once(SETTLE, move || {
            if let Some(c) = c.upgrade().filter(|c| c.turn.get() == turn) {
                c.buttons.set_sensitive(true);
            }
        });
    }

    fn act(self: &Rc<Self>) {
        let payload = self.payload.borrow().clone();
        match payload {
            Some(Payload::Link { url, .. }) => {
                // An http or https link, by classify; no shell sees it.
                if let Err(e) =
                    gio::AppInfo::launch_default_for_uri(&url, None::<&gio::AppLaunchContext>)
                {
                    (self.say)(&format!("Can't open the link: {}", e.message()));
                }
            }
            Some(Payload::Wifi(w)) => {
                if self.joining.replace(true) {
                    return;
                }
                self.buttons.set_sensitive(false);
                self.act.set_label("Joining…");
                let c = self.clone();
                glib::spawn_future_local(async move {
                    let result = crate::wifi::join(&w).await;
                    c.joining.set(false);
                    c.act.set_label("Join");
                    c.buttons.set_sensitive(true);
                    match result {
                        Ok(()) => (c.say)(&format!("Connected to {}", visible(&w.ssid, 64))),
                        Err(e) => (c.say)(&e),
                    }
                });
            }
            _ => {}
        }
    }

    fn copy(&self) {
        let text = match &*self.payload.borrow() {
            Some(Payload::Link { url, .. }) => url.clone(),
            Some(Payload::Wifi(w)) => w.password.clone(),
            Some(Payload::Text(t)) => t.clone(),
            None => return,
        };
        self.root.clipboard().set_text(&text);
        (self.say)("Copied");
    }
}
