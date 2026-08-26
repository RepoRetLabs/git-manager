//! Editor window shell: raised toolbar, primary menu, toasts, fullscreen.
//!
//! Local repository open (folder picker / HANDLES_OPEN) and a read-only
//! commit list. After open, a split shows the list and a GtkSourceView
//! preview of the selected commit’s message and unified diff.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;

use crate::chrome;
use crate::git::{self, CommitInfo};
use crate::identity::{APP_ID, APP_NAME};
use crate::settings::{self, KEY_STYLE_VARIANT};
use crate::theme;

/// Read-only SourceView pane. Message and diff buffers hold untrusted repo data.
#[derive(Clone)]
struct PreviewPane {
    stack: gtk::Stack,
    message_buf: sourceview5::Buffer,
    diff_buf: sourceview5::Buffer,
}

impl PreviewPane {
    fn show_none(&self) {
        self.message_buf.set_text("");
        self.diff_buf.set_text("");
        self.stack.set_visible_child_name("none");
    }

    fn show_preview(&self, message: &str, diff: &str) {
        self.message_buf.set_text(message);
        self.diff_buf.set_text(diff);
        self.stack.set_visible_child_name("preview");
    }
}

/// Show the application window (reuse the active window when one exists).
pub fn present(app: &adw::Application, files: &[gio::File]) {
    if let Some(existing) = app.active_window() {
        if let Ok(window) = existing.downcast::<adw::ApplicationWindow>() {
            if !files.is_empty() {
                open_files(&window, files);
            }
            window.present();
            return;
        }
    }
    spawn_window(app, files);
}

/// Text Editor `app.new-window` (Ctrl+N).
pub fn open_new_window(app: &adw::Application) {
    spawn_window(app, &[]);
}

fn spawn_window(app: &adw::Application, files: &[gio::File]) {
    let settings = settings::load();

    let empty_open = gtk::Button::builder()
        .label("Open Repository…")
        .halign(gtk::Align::Center)
        .action_name("win.open-repository")
        .css_classes(["pill", "suggested-action"])
        .build();
    let empty = adw::StatusPage::builder()
        .title(APP_NAME)
        .description("Open a local Git repository to list commits.")
        .icon_name(format!("{APP_ID}-symbolic"))
        .child(&empty_open)
        .build();

    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .show_separators(true)
        .css_classes(["boxed-list"])
        .build();
    let clamp = adw::Clamp::builder()
        .maximum_size(320)
        .tightening_threshold(240)
        .child(&list)
        .build();
    clamp.set_margin_top(12);
    clamp.set_margin_bottom(12);
    clamp.set_margin_start(12);
    clamp.set_margin_end(12);
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();

    let preview_empty = adw::StatusPage::builder()
        .title("Select a commit")
        .description("Select a commit to preview its message and diff.")
        .icon_name("view-paged-symbolic")
        .build();
    let preview = build_preview_pane(preview_empty);
    let split = adw::OverlaySplitView::builder()
        .sidebar(&scrolled)
        .content(&preview.stack)
        .min_sidebar_width(280.0)
        .max_sidebar_width(360.0)
        .sidebar_width_fraction(0.35)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .vexpand(true)
        .hexpand(true)
        .build();

    let stack = gtk::Stack::new();
    stack.add_named(&empty, Some("empty"));
    stack.add_named(&split, Some("open"));
    stack.set_visible_child_name("empty");

    let opened_repo = Rc::new(RefCell::new(None::<PathBuf>));
    let commits = Rc::new(RefCell::new(Vec::<CommitInfo>::new()));

    let header = adw::HeaderBar::new();

    let menu = gio::Menu::new();
    let theme_section = gio::Menu::new();
    let theme_item = gio::MenuItem::new(None, None);
    theme_item.set_attribute_value("custom", Some(&"theme".to_variant()));
    theme_section.append_item(&theme_item);
    menu.append_section(None, &theme_section);

    let file_section = gio::Menu::new();
    file_section.append_item(&chrome::accel_item(
        "_Open Repository…",
        "win.open-repository",
        "<Control>o",
    ));
    menu.append_section(None, &file_section);

    let window_section = gio::Menu::new();
    window_section.append_item(&chrome::accel_item(
        "_New Window",
        "app.new-window",
        "<Control>n",
    ));
    let fullscreen_item = chrome::accel_item("_Fullscreen", "win.fullscreen", "F11");
    fullscreen_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    window_section.append_item(&fullscreen_item);
    let leave_fs_item = chrome::accel_item("_Leave Fullscreen", "win.unfullscreen", "F11");
    leave_fs_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    window_section.append_item(&leave_fs_item);
    menu.append_section(None, &window_section);

    let prefs_section = gio::Menu::new();
    prefs_section.append_item(&chrome::accel_item(
        "_Preferences",
        "win.preferences",
        "<Control>comma",
    ));
    prefs_section.append(Some("_Keyboard Shortcuts"), Some("win.show-help-overlay"));
    prefs_section.append(Some(&format!("_About {APP_NAME}")), Some("app.about"));
    menu.append_section(None, &prefs_section);

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .primary(true)
        .tooltip_text(chrome::tooltip_with_shortcut("Main Menu", "F10"))
        .build();
    if let Some(popover) = menu_button.popover() {
        if let Ok(popover) = popover.downcast::<gtk::PopoverMenu>() {
            popover.add_child(&theme::selector(), "theme");
        }
    }
    let restore = gtk::Button::builder()
        .icon_name("view-restore-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut("Leave Fullscreen", "F11"))
        .action_name("win.unfullscreen")
        .has_frame(false)
        .visible(false)
        .build();
    let open = gtk::Button::builder()
        .icon_name("document-open-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Open Repository",
            "<Control>o",
        ))
        .action_name("win.open-repository")
        .build();
    header.pack_start(&open);
    header.pack_end(&restore);
    header.pack_end(&menu_button);

    let toolbar = adw::ToolbarView::new();
    toolbar.set_top_bar_style(adw::ToolbarStyle::Raised);
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&toolbar));

    list.connect_row_selected(clone!(
        #[strong]
        opened_repo,
        #[strong]
        commits,
        #[strong]
        preview,
        #[strong]
        toast_overlay,
        move |_, row| {
            on_commit_row_selected(row, &opened_repo, &commits, &preview, &toast_overlay);
        }
    ));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(APP_NAME)
        .content(&toast_overlay)
        .default_width(960)
        .default_height(560)
        .build();
    #[allow(deprecated)]
    window.set_help_overlay(Some(&chrome::shortcuts_window()));
    if let Some(settings) = settings.as_ref() {
        let group = gio::SimpleActionGroup::new();
        group.add_action(&settings.create_action(KEY_STYLE_VARIANT));
        window.insert_action_group("settings", Some(&group));
    }

    {
        let show_menu = gio::SimpleAction::new("show-primary-menu", None);
        show_menu.connect_activate(clone!(
            #[strong]
            menu_button,
            move |_, _| menu_button.popup()
        ));
        window.add_action(&show_menu);
    }
    {
        let preferences = gio::SimpleAction::new("preferences", None);
        preferences.connect_activate(clone!(
            #[strong]
            window,
            #[strong]
            settings,
            move |_, _| {
                if let Some(settings) = settings.as_ref() {
                    crate::preferences::present(&window, settings);
                }
            }
        ));
        window.add_action(&preferences);
    }
    {
        let open_repository = gio::SimpleAction::new("open-repository", None);
        open_repository.connect_activate(clone!(
            #[strong]
            window,
            #[strong]
            list,
            #[strong]
            stack,
            #[strong]
            toast_overlay,
            #[strong]
            opened_repo,
            #[strong]
            commits,
            #[strong]
            preview,
            move |_, _| {
                pick_repository(
                    &window,
                    &list,
                    &stack,
                    &toast_overlay,
                    &opened_repo,
                    &commits,
                    &preview,
                )
            }
        ));
        window.add_action(&open_repository);
    }
    {
        let open_path =
            gio::SimpleAction::new("open-repository-path", Some(&String::static_variant_type()));
        open_path.connect_activate(clone!(
            #[strong]
            list,
            #[strong]
            stack,
            #[strong]
            toast_overlay,
            #[strong]
            opened_repo,
            #[strong]
            commits,
            #[strong]
            preview,
            move |_, param| {
                let Some(path) = param.and_then(|value| value.str().map(str::to_string)) else {
                    return;
                };
                load_history(
                    Path::new(&path),
                    &list,
                    &stack,
                    &toast_overlay,
                    &opened_repo,
                    &commits,
                    &preview,
                );
            }
        ));
        window.add_action(&open_path);
    }
    install_fullscreen_actions(&window);
    wire_fullscreen_chrome(&window, &header, &restore);

    if !files.is_empty() {
        open_files(&window, files);
    }

    window.present();
}

fn open_files(window: &adw::ApplicationWindow, files: &[gio::File]) {
    let Some(path) = first_local_directory(files) else {
        add_window_toast(window, "Open a local Git repository folder.");
        return;
    };
    if let Some(action) = window.lookup_action("open-repository-path") {
        action.activate(Some(&path.to_string_lossy().as_ref().to_variant()));
    }
}

fn first_local_directory(files: &[gio::File]) -> Option<PathBuf> {
    files.iter().find_map(|file| {
        let path = file.path()?;
        path.is_dir().then_some(path)
    })
}

fn pick_repository(
    window: &adw::ApplicationWindow,
    list: &gtk::ListBox,
    stack: &gtk::Stack,
    overlay: &adw::ToastOverlay,
    opened_repo: &Rc<RefCell<Option<PathBuf>>>,
    commits: &Rc<RefCell<Vec<CommitInfo>>>,
    preview: &PreviewPane,
) {
    let dialog = gtk::FileDialog::builder()
        .title("Open Repository")
        .modal(true)
        .accept_label("Open")
        .build();
    dialog.select_folder(
        Some(window),
        gio::Cancellable::NONE,
        clone!(
            #[strong]
            list,
            #[strong]
            stack,
            #[strong]
            overlay,
            #[strong]
            opened_repo,
            #[strong]
            commits,
            #[strong]
            preview,
            move |result| {
                match result {
                    Ok(file) => match file.path() {
                        Some(path) => load_history(
                            &path,
                            &list,
                            &stack,
                            &overlay,
                            &opened_repo,
                            &commits,
                            &preview,
                        ),
                        None => {
                            overlay.add_toast(adw::Toast::new("Only local folders can be opened."))
                        }
                    },
                    Err(err) if is_dialog_dismissed(&err) => {}
                    Err(err) => overlay.add_toast(adw::Toast::new(&err.to_string())),
                }
            }
        ),
    );
}

fn is_dialog_dismissed(err: &glib::Error) -> bool {
    err.matches(gtk::DialogError::Dismissed) || err.matches(gtk::DialogError::Cancelled)
}

fn load_history(
    path: &Path,
    list: &gtk::ListBox,
    stack: &gtk::Stack,
    overlay: &adw::ToastOverlay,
    opened_repo: &RefCell<Option<PathBuf>>,
    stored: &RefCell<Vec<CommitInfo>>,
    preview: &PreviewPane,
) {
    match git::load_commits(path) {
        Ok(commits) => {
            list.unselect_all();
            preview.show_none();
            *opened_repo.borrow_mut() = Some(path.to_path_buf());
            replace_rows(list, &commits, stored);
            stack.set_visible_child_name("open");
        }
        Err(err) => {
            overlay.add_toast(adw::Toast::new(&format!(
                "Could not open repository: {err}"
            )));
        }
    }
}

fn replace_rows(list: &gtk::ListBox, commits: &[CommitInfo], stored: &RefCell<Vec<CommitInfo>>) {
    list.unselect_all();
    list.remove_all();
    *stored.borrow_mut() = commits.to_vec();
    for commit in commits {
        list.append(&commit_row(commit));
    }
    list.unselect_all();
}

fn commit_row(commit: &CommitInfo) -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(commit.subject.as_str())
        .subtitle(format!(
            "{} · {} · {}",
            commit.short_id,
            commit.author_name,
            format_commit_time(commit.time_seconds)
        ))
        .use_markup(false)
        .activatable(true)
        .build()
}

fn build_preview_pane(empty: adw::StatusPage) -> PreviewPane {
    let message_buf = sourceview5::Buffer::builder().enable_undo(false).build();
    let diff_builder = sourceview5::Buffer::builder().enable_undo(false);
    let diff_buf = match sourceview5::LanguageManager::default().language("diff") {
        Some(language) => diff_builder.language(&language).build(),
        None => diff_builder.build(),
    };

    theme::bind_sourceview_scheme(&message_buf);
    theme::bind_sourceview_scheme(&diff_buf);

    let message_view = preview_source_view(&message_buf, gtk::WrapMode::WordChar);
    let diff_view = preview_source_view(&diff_buf, gtk::WrapMode::None);
    let message_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .min_content_height(96)
        .child(&message_view)
        .build();
    let diff_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .child(&diff_view)
        .build();
    let preview_page = gtk::Paned::builder()
        .orientation(gtk::Orientation::Vertical)
        .start_child(&message_scroll)
        .end_child(&diff_scroll)
        .resize_start_child(false)
        .wide_handle(true)
        .position(140)
        .hexpand(true)
        .vexpand(true)
        .build();

    let stack = gtk::Stack::new();
    stack.add_named(&empty, Some("none"));
    stack.add_named(&preview_page, Some("preview"));
    stack.set_visible_child_name("none");
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    PreviewPane {
        stack,
        message_buf,
        diff_buf,
    }
}

fn preview_source_view(buffer: &sourceview5::Buffer, wrap: gtk::WrapMode) -> sourceview5::View {
    sourceview5::View::builder()
        .buffer(buffer)
        .editable(false)
        .monospace(true)
        .wrap_mode(wrap)
        .cursor_visible(true)
        .enable_snippets(false)
        .left_margin(8)
        .right_margin(8)
        .top_margin(8)
        .bottom_margin(8)
        .build()
}

fn on_commit_row_selected(
    row: Option<&gtk::ListBoxRow>,
    opened_repo: &RefCell<Option<PathBuf>>,
    commits: &RefCell<Vec<CommitInfo>>,
    preview: &PreviewPane,
    overlay: &adw::ToastOverlay,
) {
    let Some(row) = row else {
        preview.show_none();
        return;
    };
    let index = row.index();
    if index < 0 {
        preview.show_none();
        return;
    }
    let id = match commits.borrow().get(index as usize) {
        Some(commit) => commit.id.clone(),
        None => {
            preview.show_none();
            return;
        }
    };
    let Some(path) = opened_repo.borrow().clone() else {
        preview.show_none();
        overlay.add_toast(adw::Toast::new("No repository is open."));
        return;
    };
    match git::load_commit_preview(&path, &id) {
        Ok(loaded) => preview.show_preview(&loaded.message, &loaded.diff),
        Err(err) => {
            overlay.add_toast(adw::Toast::new(&format!(
                "Could not load commit preview: {err}"
            )));
            preview.show_none();
        }
    }
}

fn format_commit_time(seconds: i64) -> String {
    glib::DateTime::from_unix_local(seconds)
        .ok()
        .and_then(|dt| dt.format("%Y-%m-%d %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| seconds.to_string())
}

fn add_window_toast(window: &adw::ApplicationWindow, message: &str) {
    if let Some(child) = window.content() {
        if let Ok(overlay) = child.downcast::<adw::ToastOverlay>() {
            overlay.add_toast(adw::Toast::new(message));
        }
    }
}

fn install_fullscreen_actions(window: &adw::ApplicationWindow) {
    let fullscreen = gio::SimpleAction::new("fullscreen", None);
    fullscreen.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| window.fullscreen()
    ));
    window.add_action(&fullscreen);

    let unfullscreen = gio::SimpleAction::new("unfullscreen", None);
    unfullscreen.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| window.unfullscreen()
    ));
    window.add_action(&unfullscreen);

    let toggle = gio::SimpleAction::new("toggle-fullscreen", None);
    toggle.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| {
            if window.is_fullscreen() {
                window.unfullscreen();
            } else {
                window.fullscreen();
            }
        }
    ));
    window.add_action(&toggle);

    fullscreen.set_enabled(!window.is_fullscreen());
    unfullscreen.set_enabled(window.is_fullscreen());
    window.connect_fullscreened_notify(clone!(
        #[strong]
        fullscreen,
        #[strong]
        unfullscreen,
        move |window| {
            let fs = window.is_fullscreen();
            fullscreen.set_enabled(!fs);
            unfullscreen.set_enabled(fs);
        }
    ));
}

fn wire_fullscreen_chrome(
    window: &adw::ApplicationWindow,
    header: &adw::HeaderBar,
    restore: &gtk::Button,
) {
    // Header stays revealed (Debian Text Editor 48.3). Only CSD buttons hide;
    // the restore control appears in their place.
    let apply_state = {
        let header = header.clone();
        let restore = restore.clone();
        move |window: &adw::ApplicationWindow| {
            let fs = window.is_fullscreen();
            restore.set_visible(fs);
            header.set_show_start_title_buttons(!fs);
            header.set_show_end_title_buttons(!fs);
        }
    };

    apply_state(window);
    window.connect_fullscreened_notify(clone!(
        #[strong]
        apply_state,
        move |window| apply_state(window)
    ));
}
