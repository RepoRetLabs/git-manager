//! One width rule for a Repository search row.
//!
//! Each metric keeps the width of its text. Spare room goes to the filename.
//! A short allocation does not shrink a figure.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::graphene;
use gtk::gsk;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::workdir;

/// Widest text seen for the three metric columns, shared by the header and rows.
pub struct RepoColumnShare {
    widths: Cell<[i32; 3]>,
    /// False while the list is the narrow third. Widths stay as they were.
    figures: Cell<bool>,
}

impl RepoColumnShare {
    pub(crate) fn new() -> Rc<Self> {
        Rc::new(Self {
            widths: Cell::new([0; 3]),
            figures: Cell::new(true),
        })
    }

    pub(crate) fn reset(&self) {
        self.widths.set([0; 3]);
    }

    pub(crate) fn figures_shown(&self) -> bool {
        self.figures.get()
    }

    /// Show or hide the stored figures. Does not measure them again.
    pub(crate) fn set_figures_shown(&self, shown: bool) {
        self.figures.set(shown);
    }

    pub(crate) fn widths(&self) -> [i32; 3] {
        self.widths.get()
    }

    /// Keep the larger width. Returns whether any column grew.
    pub(crate) fn grow(&self, measured: [i32; 3]) -> bool {
        let mut next = self.widths.get();
        let mut grew = false;
        for (slot, width) in next.iter_mut().zip(measured) {
            let width = width.max(0);
            if width > *slot {
                *slot = width;
                grew = true;
            }
        }
        if grew {
            self.widths.set(next);
        }
        grew
    }
}

mod column_layout {
    use super::*;

    #[derive(Default)]
    pub struct RepoColumnLayout {
        pub share: RefCell<Option<Rc<RepoColumnShare>>>,
        pub gap: Cell<i32>,
        /// Header to resize when a row discovers a wider figure. None on the header.
        pub header: RefCell<Option<gtk::Widget>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RepoColumnLayout {
        const NAME: &'static str = "GitManagerRepoColumnLayout";
        type Type = super::RepoColumnLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for RepoColumnLayout {}

    impl LayoutManagerImpl for RepoColumnLayout {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                let shown = self
                    .share
                    .borrow()
                    .as_ref()
                    .is_none_or(|share| share.figures_shown());
                if !shown {
                    let floor = workdir::REPO_FIND_FILENAME_FLOOR;
                    return (floor, floor, -1, -1);
                }
                let header = self.header.borrow().clone();
                let measured = metric_widths(widget);
                let (grew, widths) = {
                    let share = self.share.borrow();
                    match share.as_ref() {
                        Some(share) => (share.grow(measured), share.widths()),
                        None => (false, [0; 3]),
                    }
                };
                if grew {
                    if let Some(header) = header {
                        if header != *widget {
                            header.queue_resize();
                        }
                    }
                }
                let request = workdir::repo_column_request(
                    self.gap.get(),
                    workdir::REPO_FIND_FILENAME_FLOOR,
                    widths,
                );
                return (request, request, -1, -1);
            }
            let mut min = 0;
            let mut nat = 0;
            let mut child = widget.first_child();
            while let Some(node) = child {
                let next = node.next_sibling();
                if node.should_layout() {
                    let (child_min, child_nat, _, _) = node.measure(orientation, for_size);
                    min = min.max(child_min);
                    nat = nat.max(child_nat);
                }
                child = next;
            }
            (min, nat, -1, -1)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            let shown = self
                .share
                .borrow()
                .as_ref()
                .is_none_or(|share| share.figures_shown());
            // Hidden figures keep their stored widths. The name takes the row.
            let (gap, floor, columns) = if shown {
                let columns = self
                    .share
                    .borrow()
                    .as_ref()
                    .map(|share| share.widths())
                    .unwrap_or([0; 3]);
                (
                    self.gap.get().max(0),
                    workdir::REPO_FIND_FILENAME_FLOOR,
                    columns,
                )
            } else {
                (0, 0, [0; 3])
            };
            let placed = workdir::place_repo_columns(width, gap, floor, columns);
            let mut children = Vec::new();
            let mut child = widget.first_child();
            while let Some(node) = child {
                let next = node.next_sibling();
                if node.should_layout() {
                    children.push(node);
                }
                child = next;
            }
            let rtl = widget.direction() == gtk::TextDirection::Rtl;
            let mut x = 0;
            for (index, node) in children.iter().enumerate() {
                let child_width = if index == 0 {
                    placed.filename
                } else if index <= 3 {
                    placed.columns[index - 1]
                } else {
                    0
                };
                place(node, x, child_width, height, baseline, rtl, width);
                x += child_width + gap;
            }
        }
    }

    /// Natural text width of each metric. The filename is the first child.
    fn metric_widths(widget: &gtk::Widget) -> [i32; 3] {
        let mut widths = [0; 3];
        let mut child = widget.first_child();
        let mut index = 0i32;
        while let Some(node) = child {
            let next = node.next_sibling();
            if node.should_layout() {
                if (1..=3).contains(&index) {
                    let (_, natural, _, _) = node.measure(gtk::Orientation::Horizontal, -1);
                    widths[(index - 1) as usize] = natural.max(0);
                }
                index += 1;
            }
            child = next;
        }
        widths
    }

    fn place(
        widget: &gtk::Widget,
        x: i32,
        width: i32,
        height: i32,
        baseline: i32,
        rtl: bool,
        total: i32,
    ) {
        let x = if rtl { total - x - width } else { x };
        let transform = if x == 0 {
            None
        } else {
            Some(gsk::Transform::new().translate(&graphene::Point::new(x as f32, 0.0)))
        };
        widget.allocate(width.max(0), height, baseline, transform);
    }
}

glib::wrapper! {
    pub struct RepoColumnLayout(ObjectSubclass<column_layout::RepoColumnLayout>)
        @extends gtk::LayoutManager;
}

impl RepoColumnLayout {
    pub(crate) fn new(share: Rc<RepoColumnShare>, gap: i32, header: Option<gtk::Widget>) -> Self {
        let layout: Self = glib::Object::new();
        let imp = layout.imp();
        imp.share.replace(Some(share));
        imp.gap.set(gap);
        imp.header.replace(header);
        layout
    }

    pub(crate) fn share(&self) -> Rc<RepoColumnShare> {
        self.imp()
            .share
            .borrow()
            .clone()
            .unwrap_or_else(RepoColumnShare::new)
    }
}
