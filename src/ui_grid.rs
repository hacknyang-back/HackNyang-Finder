//! 가상 목록이 요청한 타일만 읽는다. 썸네일은 이 창의 GDI 이미지 목록에만 둔다.
use super::*;
use std::collections::{BTreeMap, VecDeque};
const MAX: usize = 96;
const SIDE: i32 = 144;
#[derive(Default)]
struct Grid {
    images: HIMAGELIST,
    map: BTreeMap<usize, i32>,
    waiting: VecDeque<usize>,
    current: Option<usize>,
    slot: usize,
}
thread_local! {static GRID:RefCell<Grid>=RefCell::default();}
pub(super) fn image(h: HWND, i: usize) -> i32 {
    GRID.with_borrow_mut(|g| {
        if g.images == 0 {
            return -1;
        }
        if let Some(&id) = g.map.get(&i) {
            return id;
        }
        if g.current != Some(i) && !g.waiting.contains(&i) {
            if g.waiting.len() == MAX {
                g.waiting.pop_front();
            }
            g.waiting.push_back(i);
            post(h, 130, 0)
        }
        -1
    })
}
pub(super) fn active() -> bool {
    GRID.with_borrow(|g| g.images != 0)
}
pub(super) fn reset(h: HWND, enable: bool) {
    unsafe {
        let list = ctl(h, 5);
        let old = GRID.with_borrow_mut(std::mem::take);
        if old.images != 0 {
            SendMessageW(list, LVM_SETIMAGELIST, LVSIL_NORMAL as _, 0);
            ImageList_Destroy(old.images);
            SendMessageW(list, LVM_SETVIEW, LV_VIEW_DETAILS as _, 0);
        }
        if enable {
            let images = ImageList_Create(SIDE, SIDE, ILC_COLOR32, MAX as _, 1);
            if images == 0 {
                return;
            }
            GRID.with_borrow_mut(|g| g.images = images);
            SendMessageW(list, LVM_SETIMAGELIST, LVSIL_NORMAL as _, images as _);
            SendMessageW(list, LVM_SETVIEW, LV_VIEW_ICON as _, 0);
            let step = (GetDpiForWindow(h) as usize * 40 / 96 + SIDE as usize).max(172);
            SendMessageW(
                list,
                LVM_SETICONSPACING,
                0,
                (step | ((step + 48) << 16)) as _,
            );
        }
    }
}
pub(super) fn request(h: HWND, j: &mut Jobs) {
    if !active() || j.analysing || !j.done {
        return;
    }
    while let Some(i) = GRID.with_borrow_mut(|g| {
        if g.current.is_none() {
            g.waiting.pop_front()
        } else {
            None
        }
    }) {
        if unsafe { SendMessageW(ctl(h, 5), LVM_ISITEMVISIBLE, i, 0) } == 0 {
            continue;
        }
        let entry =
            PAGE.with_borrow(|p| p.line(i).and_then(|l| l.index).map(|n| p.rows[n].clone()));
        if let Some(r) = entry
            && matches!(r.ext.as_str(), "jpg" | "jpeg" | "png")
            && !r.sensitive()
            && r.meta.links == 1
        {
            GRID.with_borrow_mut(|g| g.current = Some(i));
            j.tile(i, r);
            return;
        }
        GRID.with_borrow_mut(|g| {
            g.map.insert(i, -1);
        });
    }
}
pub(super) fn ready(h: HWND, i: usize, tile: Option<Vec<u32>>) {
    let result = GRID.with_borrow_mut(|g| {
        if g.current != Some(i) || g.images == 0 {
            return false;
        }
        g.current = None;
        g.map.insert(i, -1);
        if let Some(bits) = tile.filter(|p| p.len() == (SIDE * SIDE) as usize) {
            unsafe {
                let bitmap = CreateBitmap(SIDE, SIDE, 1, 32, bits.as_ptr().cast());
                if !bitmap.is_null() {
                    let index = (g.slot % MAX) as i32;
                    let ok = if g.slot < MAX {
                        ImageList_Add(g.images, bitmap, null_mut()) == index
                    } else {
                        ImageList_Replace(g.images, index, bitmap, null_mut()) != 0
                    };
                    DeleteObject(bitmap);
                    if ok {
                        g.map.retain(|_, v| *v != index);
                        g.map.insert(i, index);
                        g.slot += 1;
                    }
                }
            }
        }
        true
    });
    if result {
        unsafe {
            SendMessageW(ctl(h, 5), LVM_REDRAWITEMS, i, i as _);
        }
    }
}
