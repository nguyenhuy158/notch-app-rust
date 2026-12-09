use super::*;
use std::cell::RefCell;

const KEY: &str = "notch.layout.v1";
pub(super) const COLUMNS: usize = 3;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Area {
    Left,
    Right,
    Toolbar,
    Unused,
}
impl Area {
    pub(super) const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Toolbar, Self::Unused];
    fn key(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Toolbar => "toolbar",
            Self::Unused => "unused",
        }
    }
    pub(super) fn title(self) -> id {
        unsafe {
            match self {
                Self::Left => l("Cột trái", "Left column"),
                Self::Right => l("Cột phải", "Right column"),
                Self::Toolbar => l("Thanh công cụ", "Toolbar"),
                Self::Unused => l("Không dùng", "Unused"),
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Layout([Vec<Action>; 3]);
impl Default for Layout {
    fn default() -> Self {
        Self([
            vec![Action::Projects],
            vec![Action::Focus],
            vec![Action::Rai, Action::Usage, Action::Awake, Action::Chirp],
        ])
    }
}
impl Layout {
    fn load(v: serde_json::Value) -> Option<Self> {
        let obj = v.as_object()?;
        let mut seen = Vec::new();
        let lists = std::array::from_fn(|i| {
            let slot = Area::ALL[i];
            let limit = if slot == Area::Toolbar {
                usize::MAX
            } else {
                COLUMNS
            };
            obj.get(slot.key())
                .and_then(|x| x.as_array())
                .into_iter()
                .flatten()
                .filter_map(|x| Action::find(x.as_str()?))
                .filter(|a| {
                    if seen.contains(a) {
                        false
                    } else {
                        seen.push(*a);
                        true
                    }
                })
                .take(limit)
                .collect()
        });
        Some(Self(lists))
    }
    fn value(&self) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        for (i, items) in self.0.iter().enumerate() {
            obj.insert(
                Area::ALL[i].key().into(),
                items.iter().map(|a| a.spec().0).collect(),
            );
        }
        obj.into()
    }
    pub(super) fn items(&self, slot: Area) -> Vec<Action> {
        if slot == Area::Unused {
            Action::ALL
                .into_iter()
                .filter(|a| !self.0.iter().any(|l| l.contains(a)))
                .collect()
        } else {
            self.0[slot as usize].clone()
        }
    }
    pub(super) fn place(&self, action: Action, slot: Area, before: Option<Action>) -> Option<Self> {
        if before == Some(action) {
            return None;
        }
        let mut next = self.clone();
        let mut source = None;
        for (i, list) in next.0.iter_mut().enumerate() {
            if let Some(j) = list.iter().position(|a| *a == action) {
                list.remove(j);
                source = Some((i, j));
                break;
            }
        }
        if slot != Area::Unused {
            let dst = &mut next.0[slot as usize];
            let at = before.and_then(|a| dst.iter().position(|x| *x == a));
            if slot != Area::Toolbar && dst.len() >= COLUMNS {
                let i = at?;
                let displaced = std::mem::replace(&mut dst[i], action);
                if let Some((col, j)) = source {
                    next.0[col].insert(j, displaced);
                }
            } else {
                dst.insert(at.unwrap_or(dst.len()), action);
            }
        }
        (next != *self).then_some(next)
    }
}
unsafe fn read() -> Layout {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let data: id = msg_send![defaults,dataForKey:ns(KEY)];
    if data != nil {
        let n: usize = msg_send![data, length];
        let bytes: *const u8 = msg_send![data, bytes];
        if !bytes.is_null() {
            if let Some(x) = serde_json::from_slice(std::slice::from_raw_parts(bytes, n))
                .ok()
                .and_then(Layout::load)
            {
                return x;
            }
        }
    }
    Layout::default()
}
thread_local! {static SAVED:RefCell<Layout>=RefCell::new(unsafe{read()});}
pub(super) fn current() -> Layout {
    SAVED.with_borrow(Clone::clone)
}
pub(super) unsafe fn save(next: Layout) {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    if next == Layout::default() {
        let _: () = msg_send![defaults,removeObjectForKey:ns(KEY)];
    } else {
        let bytes = next.value().to_string();
        let data: id = msg_send![class!(NSData),dataWithBytes:bytes.as_ptr() length:bytes.len()];
        let _: () = msg_send![defaults,setObject:data forKey:ns(KEY)];
    }
    SAVED.replace(next);
    editor::refresh();
    refresh();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_roundtrips_swift_data_and_swaps_only_over_a_chip() {
        use Action::*;
        use Area::*;
        let l = Layout::default();
        assert_eq!(Layout::load(l.value()), Some(l.clone()));
        let l = l
            .place(Awake, Left, None)
            .unwrap()
            .place(Clean, Left, None)
            .unwrap();
        assert!(l.place(Focus, Left, None).is_none());
        let l = l.place(Focus, Left, Some(Projects)).unwrap();
        assert_eq!(l.items(Left), [Focus, Awake, Clean]);
        assert_eq!(l.items(Right), [Projects]);
        let l = l.place(Focus, Unused, None).unwrap();
        assert!(l.items(Unused).contains(&Focus));
    }
}
