//! Runtime client registry (plan section 3.3).
//!
//! Runtime state is keyed by window ([`ClientId`]); per-character state is
//! looked up by name. The app feeds window observations in, and gets back the
//! events it should react to (create/relabel/destroy thumbnails).

use crate::title::{ClientTitle, parse_title};

/// Opaque window identity (the app stores an HWND value here).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientId(pub isize);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientEvent {
    Added {
        id: ClientId,
        title: ClientTitle,
    },
    Renamed {
        id: ClientId,
        from: ClientTitle,
        to: ClientTitle,
    },
    Gone {
        id: ClientId,
    },
    ForegroundChanged {
        from: Option<ClientId>,
        to: Option<ClientId>,
    },
}

#[derive(Debug, Clone)]
struct Entry {
    id: ClientId,
    title: ClientTitle,
}

#[derive(Debug, Default)]
pub struct ClientRegistry {
    /// In order of first detection; this is the default cycle order.
    clients: Vec<Entry>,
    foreground: Option<ClientId>,
}

impl ClientRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record the current title of a window **already verified** to belong to
    /// an EVE client process. A title that no longer parses as EVE removes it.
    pub fn observe(&mut self, id: ClientId, title: &str) -> Option<ClientEvent> {
        let Some(parsed) = parse_title(title) else {
            return self.remove(id);
        };
        match self.clients.iter_mut().find(|e| e.id == id) {
            Some(e) if e.title == parsed => None,
            Some(e) => {
                let from = std::mem::replace(&mut e.title, parsed.clone());
                Some(ClientEvent::Renamed {
                    id,
                    from,
                    to: parsed,
                })
            }
            None => {
                self.clients.push(Entry {
                    id,
                    title: parsed.clone(),
                });
                Some(ClientEvent::Added { id, title: parsed })
            }
        }
    }

    /// The window was destroyed (or hidden for good).
    pub fn remove(&mut self, id: ClientId) -> Option<ClientEvent> {
        let pos = self.clients.iter().position(|e| e.id == id)?;
        self.clients.remove(pos);
        if self.foreground == Some(id) {
            self.foreground = None;
        }
        Some(ClientEvent::Gone { id })
    }

    /// The foreground window changed to `id` (which may not be a client).
    pub fn set_foreground(&mut self, id: ClientId) -> Option<ClientEvent> {
        let to = self.contains(id).then_some(id);
        if to == self.foreground {
            return None;
        }
        let from = std::mem::replace(&mut self.foreground, to);
        Some(ClientEvent::ForegroundChanged { from, to })
    }

    pub fn foreground(&self) -> Option<ClientId> {
        self.foreground
    }

    pub fn contains(&self, id: ClientId) -> bool {
        self.clients.iter().any(|e| e.id == id)
    }

    pub fn title(&self, id: ClientId) -> Option<&ClientTitle> {
        self.clients.iter().find(|e| e.id == id).map(|e| &e.title)
    }

    /// Window currently logged in as `name`. If two clients somehow show the
    /// same name, the first detected wins.
    pub fn by_character(&self, name: &str) -> Option<ClientId> {
        self.clients
            .iter()
            .find(|e| e.title.character() == Some(name))
            .map(|e| e.id)
    }

    /// All client ids in detection order.
    pub fn ids(&self) -> Vec<ClientId> {
        self.clients.iter().map(|e| e.id).collect()
    }

    pub fn len(&self) -> usize {
        self.clients.len()
    }

    pub fn is_empty(&self) -> bool {
        self.clients.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: ClientId = ClientId(1);
    const B: ClientId = ClientId(2);

    #[test]
    fn add_rename_swap_gone() {
        let mut r = ClientRegistry::new();
        assert_eq!(
            r.observe(A, "EVE"),
            Some(ClientEvent::Added {
                id: A,
                title: ClientTitle::LoggedOut
            })
        );
        assert_eq!(r.observe(A, "EVE"), None, "no event when unchanged");
        assert!(matches!(
            r.observe(A, "EVE - One"),
            Some(ClientEvent::Renamed { .. })
        ));
        assert_eq!(r.by_character("One"), Some(A));
        // Character swap: logout then a different character.
        r.observe(A, "EVE");
        r.observe(A, "EVE - Two");
        assert_eq!(r.by_character("One"), None);
        assert_eq!(r.by_character("Two"), Some(A));
        assert_eq!(r.remove(A), Some(ClientEvent::Gone { id: A }));
        assert_eq!(r.remove(A), None);
        assert!(r.is_empty());
    }

    #[test]
    fn non_eve_title_removes_client() {
        let mut r = ClientRegistry::new();
        r.observe(A, "EVE - One");
        assert_eq!(
            r.observe(A, "Crash Reporter"),
            Some(ClientEvent::Gone { id: A })
        );
        assert_eq!(r.observe(B, "Not EVE"), None);
    }

    #[test]
    fn foreground_tracks_only_clients() {
        let mut r = ClientRegistry::new();
        r.observe(A, "EVE - One");
        r.observe(B, "EVE - Two");
        assert_eq!(
            r.set_foreground(A),
            Some(ClientEvent::ForegroundChanged {
                from: None,
                to: Some(A)
            })
        );
        assert_eq!(r.set_foreground(A), None);
        assert_eq!(
            r.set_foreground(ClientId(99)),
            Some(ClientEvent::ForegroundChanged {
                from: Some(A),
                to: None
            })
        );
        r.set_foreground(B);
        r.remove(B);
        assert_eq!(r.foreground(), None);
    }

    #[test]
    fn detection_order_is_kept() {
        let mut r = ClientRegistry::new();
        r.observe(B, "EVE - Two");
        r.observe(A, "EVE - One");
        assert_eq!(r.ids(), vec![B, A]);
    }
}
